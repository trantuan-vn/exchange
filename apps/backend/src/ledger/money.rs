//! Fee, VAT and tax arithmetic on `u128` atoms. Overflow rejects with `INVALID_PARAMETER`.
//!
//! ```text
//! quote_amount = floor(price * size / 10^base_decimals)
//! fee          = floor(amount * fee_bps / 10000)
//! vat          = floor(fee * vat_bps / 10000)
//! tax          = ceil(quote_amount * withholding_bps / 10000)   rounding = up
//!              = floor(quote_amount * withholding_bps / 10000)  rounding = down
//! seller_net   = quote_amount - seller_fee - seller_vat - tax
//! ```

use std::fmt;
use std::str::FromStr;

use uuid::Uuid;

use crate::errors::ExchangeError;

pub const BPS_DENOMINATOR: u128 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    Up,
    Down,
}

impl Rounding {
    pub fn as_str(self) -> &'static str {
        match self {
            Rounding::Up => "up",
            Rounding::Down => "down",
        }
    }
}

impl fmt::Display for Rounding {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Rounding {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "up" => Ok(Rounding::Up),
            "down" => Ok(Rounding::Down),
            _ => Err(format!("Invalid rounding: {s}")),
        }
    }
}

pub fn quote_amount(price: u128, size: u128, base_decimals: u8) -> Result<u128, ExchangeError> {
    let divisor = 10u128
        .checked_pow(u32::from(base_decimals))
        .ok_or_else(overflow)?;
    Ok(price.checked_mul(size).ok_or_else(overflow)? / divisor)
}

/// Fee rounded toward zero. Buyer pays on the base fill size, seller on `quote_amount`.
pub fn fee(amount: u128, fee_bps: i32) -> Result<u128, ExchangeError> {
    Ok(apply_bps(amount, fee_bps)? / BPS_DENOMINATOR)
}

/// VAT on a fee, rounded toward zero.
pub fn vat(fee: u128, vat_bps: i32) -> Result<u128, ExchangeError> {
    Ok(apply_bps(fee, vat_bps)? / BPS_DENOMINATOR)
}

/// `ceil(n / d)` for `d > 0`, equal to `(n + d - 1) / d` without the overflow on `n + d`.
pub fn ceil_div(n: u128, d: u128) -> Result<u128, ExchangeError> {
    if d == 0 {
        return Err(overflow());
    }
    Ok(n / d + u128::from(n % d != 0))
}

/// Withholding on one slice. Zero when the slice has no proceeds or the rate is zero.
pub fn tax(
    quote_amount: u128,
    withholding_bps: i32,
    rounding: Rounding,
) -> Result<u128, ExchangeError> {
    let scaled = apply_bps(quote_amount, withholding_bps)?;
    match rounding {
        Rounding::Up => ceil_div(scaled, BPS_DENOMINATOR),
        Rounding::Down => Ok(scaled / BPS_DENOMINATOR),
    }
}

pub fn seller_net(
    quote_amount: u128,
    seller_fee: u128,
    seller_vat: u128,
    tax: u128,
) -> Result<u128, ExchangeError> {
    quote_amount
        .checked_sub(seller_fee)
        .and_then(|rest| rest.checked_sub(seller_vat))
        .and_then(|rest| rest.checked_sub(tax))
        .ok_or(ExchangeError::TaxExceedsProceeds)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Withholding {
    pub bps: i32,
    pub rounding: Rounding,
}

/// Rates for one slice. Maker/taker is already resolved to buyer/seller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FillRates {
    pub buyer_fee_bps: i32,
    pub seller_fee_bps: i32,
    pub vat_bps: i32,
    /// `None` when the seller is not subject to withholding.
    pub withholding: Option<Withholding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FillAmounts {
    pub pay: u128,
    /// Base atoms.
    pub buyer_fee: u128,
    /// Base atoms, VAT on `buyer_fee`.
    pub buyer_vat: u128,
    /// Base atoms credited to the buyer: `size - buyer_fee - buyer_vat`.
    pub buyer_receives: u128,
    /// Quote atoms.
    pub seller_fee: u128,
    /// Quote atoms, VAT on `seller_fee`.
    pub seller_vat: u128,
    /// Quote atoms withheld from the seller.
    pub tax: u128,
    /// Quote atoms credited to the seller.
    pub seller_net: u128,
}

impl FillAmounts {
    /// Proceeds for the cost-basis ledger: `pay - seller_fee - seller_vat`.
    pub fn proceeds(&self) -> u128 {
        self.pay - self.seller_fee - self.seller_vat
    }
}

/// Every amount of one slice at `price` for `size` base atoms.
pub fn fill_amounts(
    price: u128,
    size: u128,
    base_decimals: u8,
    rates: FillRates,
) -> Result<FillAmounts, ExchangeError> {
    let pay = quote_amount(price, size, base_decimals)?;
    let buyer_fee = fee(size, rates.buyer_fee_bps)?;
    let buyer_vat = vat(buyer_fee, rates.vat_bps)?;
    let buyer_receives = size
        .checked_sub(buyer_fee)
        .and_then(|rest| rest.checked_sub(buyer_vat))
        .ok_or_else(|| ExchangeError::InvalidParameter {
            message: "buyer fee and VAT exceed the fill size".to_string(),
        })?;
    let seller_fee = fee(pay, rates.seller_fee_bps)?;
    let seller_vat = vat(seller_fee, rates.vat_bps)?;
    let tax = match rates.withholding {
        Some(withholding) => tax(pay, withholding.bps, withholding.rounding)?,
        None => 0,
    };
    let seller_net = seller_net(pay, seller_fee, seller_vat, tax)?;
    Ok(FillAmounts {
        pay,
        buyer_fee,
        buyer_vat,
        buyer_receives,
        seller_fee,
        seller_vat,
        tax,
        seller_net,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenLot {
    pub id: Uuid,
    pub size_remaining: u128,
    /// `None` for a lot opened by a deposit, whose cost is unknown (spec C 5.6).
    pub cost_remaining: Option<u128>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disposal {
    /// `None` for the part of the sale no open lot covers.
    pub lot_id: Option<Uuid>,
    pub size: u128,
    pub cost_quote: Option<u128>,
    pub proceeds_quote: u128,
}

/// FIFO disposal of `fill_size` against `lots` (already in `created_at, id` order).
/// Uncovered size gets one disposal without a lot or cost. Proceeds split by size,
/// floor on each line except the last, which takes the remainder.
pub fn allocate_disposals(
    lots: &[OpenLot],
    fill_size: u128,
    proceeds: u128,
) -> Result<Vec<Disposal>, ExchangeError> {
    let mut disposals = Vec::new();
    let mut remaining = fill_size;
    for lot in lots {
        if remaining == 0 {
            break;
        }
        if lot.size_remaining == 0 {
            continue;
        }
        let take = remaining.min(lot.size_remaining);
        let cost = match lot.cost_remaining {
            None => None,
            Some(cost) if take == lot.size_remaining => Some(cost),
            Some(cost) => Some(cost.checked_mul(take).ok_or_else(overflow)? / lot.size_remaining),
        };
        disposals.push(Disposal {
            lot_id: Some(lot.id),
            size: take,
            cost_quote: cost,
            proceeds_quote: 0,
        });
        remaining -= take;
    }
    if remaining > 0 {
        disposals.push(Disposal {
            lot_id: None,
            size: remaining,
            cost_quote: None,
            proceeds_quote: 0,
        });
    }
    let mut allocated = 0u128;
    let last = disposals.len().saturating_sub(1);
    for (index, disposal) in disposals.iter_mut().enumerate() {
        disposal.proceeds_quote = if index == last {
            proceeds - allocated
        } else {
            proceeds.checked_mul(disposal.size).ok_or_else(overflow)? / fill_size
        };
        allocated += disposal.proceeds_quote;
    }
    Ok(disposals)
}

fn apply_bps(amount: u128, bps: i32) -> Result<u128, ExchangeError> {
    if !(0..=10_000).contains(&bps) {
        return Err(ExchangeError::InvalidParameter {
            message: "bps out of range".to_string(),
        });
    }
    amount.checked_mul(bps as u128).ok_or_else(overflow)
}

fn overflow() -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: "integer overflow".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vn_rates() -> FillRates {
        FillRates {
            buyer_fee_bps: 10,
            seller_fee_bps: 10,
            vat_bps: 0,
            withholding: Some(Withholding {
                bps: 10,
                rounding: Rounding::Up,
            }),
        }
    }

    #[test]
    fn mon9_fixture() {
        let amounts = fill_amounts(10_000, 100, 0, vn_rates()).unwrap();
        assert_eq!(amounts.pay, 1_000_000);
        assert_eq!(amounts.buyer_fee, 0);
        assert_eq!(amounts.buyer_receives, 100);
        assert_eq!(amounts.seller_fee, 1_000);
        assert_eq!(amounts.tax, 1_000);
        assert_eq!(amounts.seller_net, 998_000);
    }

    #[test]
    fn rounding_points() {
        for (pay, fee_expected, tax_expected, net_expected) in [
            (1_000_000u128, 1_000u128, 1_000u128, 998_000u128),
            (1, 0, 1, 0),
            (10_001, 10, 11, 9_980),
        ] {
            let amounts = fill_amounts(pay, 1, 0, vn_rates()).unwrap();
            assert_eq!(amounts.pay, pay);
            assert_eq!(amounts.seller_fee, fee_expected, "fee at pay {pay}");
            assert_eq!(amounts.tax, tax_expected, "tax at pay {pay}");
            assert_eq!(amounts.seller_net, net_expected, "net at pay {pay}");
        }
    }

    #[test]
    fn rounding_down_floors() {
        assert_eq!(tax(10_001, 10, Rounding::Down).unwrap(), 10);
        assert_eq!(tax(1, 10, Rounding::Down).unwrap(), 0);
    }

    #[test]
    fn zero_quote_has_no_tax() {
        assert_eq!(tax(0, 10, Rounding::Up).unwrap(), 0);
    }

    #[test]
    fn ceil_div_matches_formula() {
        for (n, d) in [(0u128, 7u128), (1, 7), (7, 7), (8, 7), (10_010_000, 10_000)] {
            assert_eq!(ceil_div(n, d).unwrap(), (n + d - 1) / d);
        }
        assert_eq!(ceil_div(u128::MAX, 2).unwrap(), u128::MAX / 2 + 1);
    }

    #[test]
    fn misconfigured_schedule_exceeds_proceeds() {
        let rates = FillRates {
            buyer_fee_bps: 0,
            seller_fee_bps: 10_000,
            vat_bps: 0,
            withholding: Some(Withholding {
                bps: 10,
                rounding: Rounding::Up,
            }),
        };
        assert!(matches!(
            fill_amounts(1_000, 1, 0, rates),
            Err(ExchangeError::TaxExceedsProceeds)
        ));
    }

    #[test]
    fn vat_is_on_the_fee() {
        let rates = FillRates {
            buyer_fee_bps: 100,
            seller_fee_bps: 100,
            vat_bps: 1_000,
            withholding: None,
        };
        let amounts = fill_amounts(1_000, 10_000, 0, rates).unwrap();
        assert_eq!(amounts.buyer_fee, 100);
        assert_eq!(amounts.buyer_vat, 10);
        assert_eq!(amounts.buyer_receives, 9_890);
        assert_eq!(amounts.seller_fee, 100_000);
        assert_eq!(amounts.seller_vat, 10_000);
        assert_eq!(amounts.seller_net, 10_000_000 - 110_000);
    }

    #[test]
    fn overflow_is_invalid_parameter() {
        assert!(matches!(
            quote_amount(u128::MAX, 2, 0),
            Err(ExchangeError::InvalidParameter { .. })
        ));
    }

    #[test]
    fn disposals_fifo_with_uncovered_tail() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let lots = [
            OpenLot {
                id: a,
                size_remaining: 30,
                cost_remaining: Some(300),
            },
            OpenLot {
                id: b,
                size_remaining: 50,
                cost_remaining: Some(1_000),
            },
        ];
        let disposals = allocate_disposals(&lots, 100, 1_001).unwrap();
        assert_eq!(disposals.len(), 3);
        assert_eq!(
            disposals[0],
            Disposal {
                lot_id: Some(a),
                size: 30,
                cost_quote: Some(300),
                proceeds_quote: 300
            }
        );
        assert_eq!(
            disposals[1],
            Disposal {
                lot_id: Some(b),
                size: 50,
                cost_quote: Some(1_000),
                proceeds_quote: 500
            }
        );
        assert_eq!(
            disposals[2],
            Disposal {
                lot_id: None,
                size: 20,
                cost_quote: None,
                proceeds_quote: 201
            }
        );
    }

    #[test]
    fn partial_lot_prorates_cost() {
        let a = Uuid::new_v4();
        let lots = [OpenLot {
            id: a,
            size_remaining: 3,
            cost_remaining: Some(100),
        }];
        let disposals = allocate_disposals(&lots, 1, 50).unwrap();
        assert_eq!(
            disposals,
            vec![Disposal {
                lot_id: Some(a),
                size: 1,
                cost_quote: Some(33),
                proceeds_quote: 50
            }]
        );
    }
}
