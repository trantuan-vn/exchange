//! Realized quote PnL for `user_bot` fills. Buys stay open until a later sell consumes them FIFO.
//! Daily loss counts only negative closes since midnight in Asia/Ho_Chi_Minh.

use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use uuid::Uuid;

use crate::errors::ExchangeError;
use crate::models::domain::Side;

/// One fill already net of the base fee. `quote_amount` is the slice `pay`.
#[derive(Clone, Debug)]
pub struct PnlSlice {
    pub id: Uuid,
    pub side: Side,
    pub base_amount: u128,
    pub quote_amount: u128,
    pub fee_quote: u128,
    pub tax_quote: u128,
    pub at: DateTime<Utc>,
}

/// `closed_quote_pnl` aligned with `slices`. Buys are 0. A sell is net quote received minus FIFO cost.
pub fn assign_closed_pnl(slices: &[PnlSlice]) -> Result<Vec<i128>, ExchangeError> {
    let mut order: Vec<usize> = (0..slices.len()).collect();
    order.sort_by(|&left, &right| {
        slices[left]
            .at
            .cmp(&slices[right].at)
            .then(slices[left].id.cmp(&slices[right].id))
    });
    let mut closed = vec![0i128; slices.len()];
    let mut lots: Vec<(u128, u128)> = Vec::new();
    for index in order {
        let slice = &slices[index];
        if slice.base_amount == 0 {
            return Err(invalid("pnl slice needs a base amount"));
        }
        match slice.side {
            Side::Buy => lots.push((slice.base_amount, slice.quote_amount)),
            Side::Sell => {
                let net = net_quote(slice)?;
                let mut left = slice.base_amount;
                let mut cost = 0u128;
                for lot in &mut lots {
                    if left == 0 {
                        break;
                    }
                    if lot.0 == 0 {
                        continue;
                    }
                    let take = left.min(lot.0);
                    let part = if take == lot.0 {
                        lot.1
                    } else {
                        take.checked_mul(lot.1).ok_or_else(overflow)? / lot.0
                    };
                    lot.0 -= take;
                    lot.1 = lot.1.checked_sub(part).ok_or_else(overflow)?;
                    cost = cost.checked_add(part).ok_or_else(overflow)?;
                    left -= take;
                }
                if left > 0 {
                    return Err(invalid("sell exceeds open buys"));
                }
                closed[index] = net.checked_sub(as_i128(cost)?).ok_or_else(overflow)?;
            }
        }
    }
    Ok(closed)
}

/// Sum of realized losses (`-closed_quote_pnl` where that value is negative) since local midnight.
pub fn daily_loss(
    entries: &[(DateTime<Utc>, i128)],
    now: DateTime<Utc>,
) -> Result<u128, ExchangeError> {
    let start = venue_day_start(now);
    let mut loss = 0u128;
    for (at, pnl) in entries {
        if *at >= start && *pnl < 0 {
            loss = loss.checked_add(pnl.unsigned_abs()).ok_or_else(overflow)?;
        }
    }
    Ok(loss)
}

/// 00:00 Asia/Ho_Chi_Minh of the venue day that contains `now`, as UTC.
pub fn venue_day_start(now: DateTime<Utc>) -> DateTime<Utc> {
    let offset = FixedOffset::east_opt(7 * 3600).expect("ICT offset");
    let local = now.with_timezone(&offset);
    let midnight = local.date_naive().and_hms_opt(0, 0, 0).expect("midnight");
    offset
        .from_local_datetime(&midnight)
        .single()
        .expect("ICT has no fold")
        .with_timezone(&Utc)
}

fn net_quote(slice: &PnlSlice) -> Result<i128, ExchangeError> {
    let charges = slice
        .fee_quote
        .checked_add(slice.tax_quote)
        .ok_or_else(overflow)?;
    let net = slice
        .quote_amount
        .checked_sub(charges)
        .ok_or_else(|| invalid("quote fee and tax exceed pay"))?;
    as_i128(net)
}

fn as_i128(value: u128) -> Result<i128, ExchangeError> {
    i128::try_from(value).map_err(|_| overflow())
}

fn invalid(message: &str) -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: message.to_string(),
    }
}

fn overflow() -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: "integer overflow".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    fn slice(id: u128, side: Side, base: u128, quote: u128, at: DateTime<Utc>) -> PnlSlice {
        PnlSlice {
            id: Uuid::from_u128(id),
            side,
            base_amount: base,
            quote_amount: quote,
            fee_quote: 0,
            tax_quote: 0,
            at,
        }
    }

    #[test]
    fn risk_4_buy_two_sell_one_closes_only_the_sold_portion() {
        let at = Utc.with_ymd_and_hms(2026, 12, 11, 3, 0, 0).unwrap();
        let slices = vec![
            slice(1, Side::Buy, 2, 200, at),
            slice(2, Side::Sell, 1, 60, at + Duration::seconds(1)),
        ];
        let closed = assign_closed_pnl(&slices).unwrap();
        assert_eq!(closed[0], 0);
        // Cost of 1 from the lot of 2 is floor(1 * 200 / 2) = 100. Net received is 60.
        assert_eq!(closed[1], -40);
        let loss = daily_loss(&[(slices[0].at, closed[0]), (slices[1].at, closed[1])], at).unwrap();
        assert_eq!(loss, 40);
    }

    #[test]
    fn daily_loss_starts_at_ho_chi_minh_midnight() {
        let now = Utc.with_ymd_and_hms(2026, 12, 10, 17, 30, 0).unwrap();
        let before = Utc.with_ymd_and_hms(2026, 12, 10, 16, 59, 0).unwrap();
        let midnight = Utc.with_ymd_and_hms(2026, 12, 10, 17, 0, 0).unwrap();
        assert_eq!(venue_day_start(now), midnight);
        assert_eq!(daily_loss(&[(before, -5), (midnight, -7)], now).unwrap(), 7);
    }

    #[test]
    fn fifo_consumes_the_oldest_buy_first() {
        let at = Utc.with_ymd_and_hms(2026, 12, 11, 3, 0, 0).unwrap();
        let slices = vec![
            slice(1, Side::Buy, 1, 10, at),
            slice(2, Side::Buy, 1, 30, at + Duration::seconds(1)),
            slice(3, Side::Sell, 1, 8, at + Duration::seconds(2)),
        ];
        let closed = assign_closed_pnl(&slices).unwrap();
        assert_eq!(closed[2], -2);
        assert_eq!(
            daily_loss(
                &[
                    (slices[0].at, closed[0]),
                    (slices[1].at, closed[1]),
                    (slices[2].at, closed[2])
                ],
                at
            )
            .unwrap(),
            2
        );
    }
}
