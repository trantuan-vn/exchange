use crate::errors::ExchangeError;

pub use crate::ledger::money::{fee as fee_on, quote_amount};

/// Worst buy price allowed against `best_ask`, snapped down to the tick.
pub fn buy_cap(best_ask: u128, bps: i32, tick: u128) -> Result<u128, ExchangeError> {
    if bps < 0 || tick == 0 {
        return Err(ExchangeError::InvalidParameter {
            message: "invalid slippage cap".to_string(),
        });
    }
    let factor = 10_000u128.checked_add(bps as u128).ok_or_else(overflow)?;
    let num = best_ask.checked_mul(factor).ok_or_else(overflow)?;
    let mut cap = num / 10_000;
    let remainder = cap % tick;
    if remainder != 0 {
        cap -= remainder;
    }
    Ok(cap)
}

/// Worst sell price allowed against `best_bid`, snapped up to the tick.
pub fn sell_cap(best_bid: u128, bps: i32, tick: u128) -> Result<u128, ExchangeError> {
    if !(0..=10_000).contains(&bps) || tick == 0 {
        return Err(ExchangeError::InvalidParameter {
            message: "invalid slippage cap".to_string(),
        });
    }
    let factor = 10_000u128 - bps as u128;
    let num = best_bid.checked_mul(factor).ok_or_else(overflow)?;
    let quotient = num / 10_000;
    let mut cap = if num % 10_000 == 0 {
        quotient
    } else {
        quotient.checked_add(1).ok_or_else(overflow)?
    };
    let remainder = cap % tick;
    if remainder != 0 {
        cap = cap.checked_add(tick - remainder).ok_or_else(overflow)?;
    }
    Ok(cap)
}

/// Quote released by one buy slice. The completing slice returns whatever is still locked.
pub fn buy_slice_release(
    lock_price: u128,
    fill_size: u128,
    quote_locked: u128,
    completes: bool,
    base_decimals: u8,
) -> Result<u128, ExchangeError> {
    let release = if completes {
        quote_locked
    } else {
        let slice = quote_amount(lock_price, fill_size, base_decimals)?;
        if slice > quote_locked {
            return Err(ExchangeError::InvalidParameter {
                message: "buy slice release exceeds quote still locked".to_string(),
            });
        }
        slice
    };
    Ok(release)
}

/// Limit-price band around `reference`. `low` rounds up, `high` rounds down, then both snap to `tick`.
///
/// ```text
/// low  = ceil(ref * (10000 - bps) / 10000)
/// high = floor(ref * (10000 + bps) / 10000)
/// ```
pub fn price_band(reference: u128, bps: i32, tick: u128) -> Result<(u128, u128), ExchangeError> {
    if bps < 0 || tick == 0 {
        return Err(overflow());
    }
    let high_factor = 10_000u128.checked_add(bps as u128).ok_or_else(overflow)?;
    let high_num = reference.checked_mul(high_factor).ok_or_else(overflow)?;
    let mut high = high_num / 10_000;
    let mut low = if bps >= 10_000 {
        0
    } else {
        let low_factor = 10_000u128 - bps as u128;
        let low_num = reference.checked_mul(low_factor).ok_or_else(overflow)?;
        let quotient = low_num / 10_000;
        if low_num % 10_000 == 0 {
            quotient
        } else {
            quotient.checked_add(1).ok_or_else(overflow)?
        }
    };
    if low % tick != 0 {
        low = low.checked_add(tick - (low % tick)).ok_or_else(overflow)?;
    }
    if high % tick != 0 {
        high -= high % tick;
    }
    Ok((low, high))
}

fn overflow() -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: "integer overflow".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buy_cap_snaps_down_to_tick() {
        assert_eq!(buy_cap(1_000, 500, 100).unwrap(), 1_000);
        assert_eq!(buy_cap(10_000, 500, 1).unwrap(), 10_500);
    }

    #[test]
    fn sell_cap_snaps_up_to_tick() {
        assert_eq!(sell_cap(10_000, 500, 100).unwrap(), 9_500);
        assert_eq!(sell_cap(10_050, 0, 100).unwrap(), 10_100);
    }

    #[test]
    fn completing_slice_returns_the_locked_remainder() {
        assert_eq!(buy_slice_release(10, 1, 4, true, 0).unwrap(), 4);
    }

    #[test]
    fn partial_release_uses_lock_price() {
        assert_eq!(buy_slice_release(10, 2, 100, false, 0).unwrap(), 20);
    }

    #[test]
    fn price_band_rounds_then_snaps_to_tick() {
        assert_eq!(price_band(10_000, 500, 1).unwrap(), (9_500, 10_500));
        assert_eq!(price_band(10_050, 500, 100).unwrap(), (9_600, 10_500));
    }

    #[test]
    fn price_band_overflow_rejects() {
        assert!(price_band(u128::MAX, 1, 1).is_err());
    }
}
