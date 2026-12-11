//! Grid prices and the quote locked at arm time.
//! Level prices are integers. Geometric ratios use rational arithmetic, then snap to the tick.

use crate::errors::ExchangeError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    Arithmetic,
    Geometric,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridConfig {
    pub lower_price: u128,
    pub upper_price: u128,
    pub levels: u32,
    pub quote_budget: u128,
    pub spacing: Spacing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuyLevel {
    pub index: usize,
    pub price: u128,
    pub size: u128,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridPlan {
    pub prices: Vec<u128>,
    pub quote_each: u128,
    pub max_quote_locked: u128,
    pub buys: Vec<BuyLevel>,
}

pub fn parse_config(value: &serde_json::Value) -> Result<GridConfig, ExchangeError> {
    let spacing = match value.get("spacing").and_then(|item| item.as_str()) {
        Some("arithmetic") => Spacing::Arithmetic,
        Some("geometric") => Spacing::Geometric,
        _ => return Err(invalid("spacing must be arithmetic or geometric")),
    };
    let levels = parse_u32(value.get("levels"), "levels")?;
    Ok(GridConfig {
        lower_price: parse_u128(value.get("lower_price"), "lower_price")?,
        upper_price: parse_u128(value.get("upper_price"), "upper_price")?,
        levels,
        quote_budget: parse_u128(value.get("quote_budget"), "quote_budget")?,
        spacing,
    })
}

pub fn canonical(config: &GridConfig) -> serde_json::Value {
    serde_json::json!({
        "lower_price": config.lower_price.to_string(),
        "upper_price": config.upper_price.to_string(),
        "levels": config.levels.to_string(),
        "quote_budget": config.quote_budget.to_string(),
        "spacing": match config.spacing {
            Spacing::Arithmetic => "arithmetic",
            Spacing::Geometric => "geometric",
        }
    })
}

/// Prices, buy sizes, and `max_quote_locked` for the reference price in force now.
pub fn plan(
    config: &GridConfig,
    tick: u128,
    lot: u128,
    min_size: u128,
    base_decimals: u8,
    reference: u128,
) -> Result<GridPlan, ExchangeError> {
    if config.levels < 2 || config.levels > 100 {
        return Err(invalid("levels must be from 2 to 100"));
    }
    if config.quote_budget == 0 {
        return Err(invalid("quote_budget must be positive"));
    }
    if tick == 0 || lot == 0 {
        return Err(invalid("market tick and lot must be positive"));
    }
    if config.lower_price == 0 || config.lower_price >= config.upper_price {
        return Err(invalid("lower_price must be below upper_price"));
    }
    if config.lower_price % tick != 0 || config.upper_price % tick != 0 {
        return Err(invalid("grid prices must match the tick"));
    }
    let prices = level_prices(
        config.spacing,
        config.lower_price,
        config.upper_price,
        config.levels,
        tick,
    )?;
    let buys: Vec<usize> = prices
        .iter()
        .enumerate()
        .filter(|(_, price)| **price < reference)
        .map(|(index, _)| index)
        .collect();
    if buys.is_empty() {
        return Err(invalid("no grid level is below the reference price"));
    }
    let quote_each = config.quote_budget / buys.len() as u128;
    if quote_each == 0 {
        return Err(invalid("quote_budget does not cover a buy level"));
    }
    let mut planned = Vec::with_capacity(buys.len());
    for index in buys {
        let price = prices[index];
        let size = limit_size(quote_each, price, base_decimals)?;
        if size < min_size || size % lot != 0 {
            return Err(invalid(
                "a grid buy is below the minimum size or off the lot",
            ));
        }
        planned.push(BuyLevel { index, price, size });
    }
    let max_quote_locked = quote_each
        .checked_mul(planned.len() as u128)
        .ok_or_else(|| invalid("quote lock overflow"))?;
    Ok(GridPlan {
        prices,
        quote_each,
        max_quote_locked,
        buys: planned,
    })
}

pub fn level_prices(
    spacing: Spacing,
    lower: u128,
    upper: u128,
    levels: u32,
    tick: u128,
) -> Result<Vec<u128>, ExchangeError> {
    let count = levels as usize;
    let mut prices = Vec::with_capacity(count);
    match spacing {
        Spacing::Arithmetic => {
            let steps = u128::from(levels - 1);
            let span = upper - lower;
            let divisor = steps
                .checked_mul(tick)
                .ok_or_else(|| invalid("tick span overflow"))?;
            if divisor == 0 || span % divisor != 0 {
                return Err(invalid("arithmetic grid does not land on ticks"));
            }
            let step = span / steps;
            for index in 0..levels {
                let price = lower
                    .checked_add(
                        u128::from(index)
                            .checked_mul(step)
                            .ok_or_else(|| invalid("grid price overflow"))?,
                    )
                    .ok_or_else(|| invalid("grid price overflow"))?;
                prices.push(price);
            }
        }
        Spacing::Geometric => {
            let steps = levels - 1;
            for index in 0..levels {
                let raw = geometric_price(lower, upper, steps, index)?;
                let price = round_to_tick(raw, tick)?;
                prices.push(price);
            }
        }
    }
    if prices.first() != Some(&lower) || prices.iter().any(|price| *price == 0) {
        return Err(invalid("grid prices collapsed"));
    }
    if prices.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(invalid("geometric grid prices collide after the tick"));
    }
    if prices.iter().any(|price| *price > upper) {
        return Err(invalid("geometric grid price is above the upper bound"));
    }
    Ok(prices)
}

/// Sell `increment` only while inventory still holds that base. Equal bought and sold sells nothing.
pub fn sell_quantity(base_bought: u128, base_sold: u128, increment: u128) -> Option<u128> {
    if increment == 0 {
        return None;
    }
    let open = base_bought.saturating_sub(base_sold);
    if open < increment {
        None
    } else {
        Some(increment)
    }
}

pub fn limit_size(quote: u128, price: u128, base_decimals: u8) -> Result<u128, ExchangeError> {
    if price == 0 {
        return Err(invalid("price is zero"));
    }
    let scale = 10u128
        .checked_pow(u32::from(base_decimals))
        .ok_or_else(|| invalid("base decimals overflow"))?;
    Ok(quote
        .checked_mul(scale)
        .ok_or_else(|| invalid("size overflow"))?
        / price)
}

fn geometric_price(
    lower: u128,
    upper: u128,
    steps: u32,
    index: u32,
) -> Result<u128, ExchangeError> {
    if index == 0 {
        return Ok(lower);
    }
    if index == steps {
        return Ok(upper);
    }
    big::geometric_price(lower, upper, steps, index)
}

fn round_to_tick(price: u128, tick: u128) -> Result<u128, ExchangeError> {
    if tick == 0 {
        return Err(invalid("tick is zero"));
    }
    let remainder = price % tick;
    if remainder == 0 {
        return Ok(price);
    }
    if remainder * 2 >= tick {
        price
            .checked_add(tick - remainder)
            .ok_or_else(|| invalid("tick round overflow"))
    } else {
        Ok(price - remainder)
    }
}

fn invalid(message: &str) -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: message.to_string(),
    }
}

pub fn parse_u128(value: Option<&serde_json::Value>, field: &str) -> Result<u128, ExchangeError> {
    let Some(value) = value else {
        return Err(invalid(&format!("{field} is required")));
    };
    match value {
        serde_json::Value::String(text) => parse_u128_str(text, field),
        serde_json::Value::Number(number) => {
            if let Some(parsed) = number.as_u64() {
                Ok(u128::from(parsed))
            } else {
                Err(invalid(&format!("{field} must be an integer string")))
            }
        }
        _ => Err(invalid(&format!("{field} must be an integer string"))),
    }
}

fn parse_u32(value: Option<&serde_json::Value>, field: &str) -> Result<u32, ExchangeError> {
    let parsed = parse_u128(value, field)?;
    u32::try_from(parsed).map_err(|_| invalid(&format!("{field} is out of range")))
}

fn parse_u128_str(text: &str, field: &str) -> Result<u128, ExchangeError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid(&format!("{field} must be an integer string")));
    }
    text.parse()
        .map_err(|_| invalid(&format!("{field} must be an integer string")))
}

/// Little-endian base 2^32. Used only to place geometric levels on a tick.
mod big {
    use super::invalid;
    use crate::errors::ExchangeError;

    #[derive(Clone)]
    struct Big {
        limbs: Vec<u32>,
    }

    impl Big {
        fn from_u128(value: u128) -> Self {
            Self {
                limbs: vec![
                    value as u32,
                    (value >> 32) as u32,
                    (value >> 64) as u32,
                    (value >> 96) as u32,
                ],
            }
            .trimmed()
        }

        fn trimmed(mut self) -> Self {
            while self.limbs.len() > 1 && self.limbs.last() == Some(&0) {
                self.limbs.pop();
            }
            if self.limbs.is_empty() {
                self.limbs.push(0);
            }
            self
        }

        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            let a = trim_len(&self.limbs);
            let b = trim_len(&other.limbs);
            a.cmp(&b).then_with(|| {
                self.limbs[..a]
                    .iter()
                    .rev()
                    .cmp(other.limbs[..b].iter().rev())
            })
        }

        fn add(&self, other: &Self) -> Self {
            let n = self.limbs.len().max(other.limbs.len());
            let mut limbs = Vec::with_capacity(n + 1);
            let mut carry = 0u64;
            for index in 0..n {
                let left = u64::from(*self.limbs.get(index).unwrap_or(&0));
                let right = u64::from(*other.limbs.get(index).unwrap_or(&0));
                let sum = left + right + carry;
                limbs.push(sum as u32);
                carry = sum >> 32;
            }
            if carry != 0 {
                limbs.push(carry as u32);
            }
            Self { limbs }.trimmed()
        }

        fn mul(&self, other: &Self) -> Self {
            let mut limbs = vec![0u32; self.limbs.len() + other.limbs.len()];
            for (i, left) in self.limbs.iter().copied().enumerate() {
                let mut carry = 0u64;
                for (j, right) in other.limbs.iter().copied().enumerate() {
                    let slot = i + j;
                    let product =
                        u64::from(left) * u64::from(right) + u64::from(limbs[slot]) + carry;
                    limbs[slot] = product as u32;
                    carry = product >> 32;
                }
                let mut slot = i + other.limbs.len();
                while carry != 0 {
                    if slot == limbs.len() {
                        limbs.push(0);
                    }
                    let sum = u64::from(limbs[slot]) + carry;
                    limbs[slot] = sum as u32;
                    carry = sum >> 32;
                    slot += 1;
                }
            }
            Self { limbs }.trimmed()
        }
    }

    fn trim_len(limbs: &[u32]) -> usize {
        let mut n = limbs.len();
        while n > 1 && limbs[n - 1] == 0 {
            n -= 1;
        }
        n
    }

    pub fn geometric_price(
        lower: u128,
        upper: u128,
        steps: u32,
        index: u32,
    ) -> Result<u128, ExchangeError> {
        let target = pow_u128(lower, steps - index).mul(&pow_u128(upper, index));
        nearest_root(&target, steps, lower, upper)
    }

    fn pow_u128(base: u128, exp: u32) -> Big {
        let mut result = Big::from_u128(1);
        let mut factor = Big::from_u128(base);
        let mut exp = exp;
        while exp > 0 {
            if exp & 1 == 1 {
                result = result.mul(&factor);
            }
            factor = factor.mul(&factor);
            exp >>= 1;
        }
        result
    }

    /// Integer closest to `target ^ (1/steps)`, clamped to `lower..=upper`.
    fn nearest_root(
        target: &Big,
        steps: u32,
        lower: u128,
        upper: u128,
    ) -> Result<u128, ExchangeError> {
        if steps == 0 {
            return Err(invalid("geometric step is zero"));
        }
        let mut lo = lower;
        let mut hi = upper;
        let mut best = lower;
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            match pow_u128(mid, steps).cmp(target) {
                std::cmp::Ordering::Greater => {
                    if mid == 0 {
                        break;
                    }
                    hi = mid - 1;
                }
                std::cmp::Ordering::Equal => return Ok(mid),
                std::cmp::Ordering::Less => {
                    best = mid;
                    if mid == u128::MAX {
                        break;
                    }
                    lo = mid + 1;
                }
            }
        }
        if best >= upper {
            return Ok(upper);
        }
        let floor_pow = pow_u128(best, steps);
        let ceil_pow = pow_u128(best + 1, steps);
        let twice = target.add(target);
        let sum = floor_pow.add(&ceil_pow);
        if sum.cmp(&twice) != std::cmp::Ordering::Greater {
            Ok(best + 1)
        } else {
            Ok(best)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_prices_land_on_the_step() {
        let prices = level_prices(Spacing::Arithmetic, 8_000, 12_000, 3, 1_000).unwrap();
        assert_eq!(prices, vec![8_000, 10_000, 12_000]);
    }

    #[test]
    fn arithmetic_off_tick_is_rejected() {
        assert!(level_prices(Spacing::Arithmetic, 8_000, 12_000, 3, 3_000).is_err());
    }

    #[test]
    fn geometric_exact_powers_stay_on_ticks() {
        let prices = level_prices(Spacing::Geometric, 1_000, 8_000, 4, 1_000).unwrap();
        assert_eq!(prices, vec![1_000, 2_000, 4_000, 8_000]);
    }

    #[test]
    fn geometric_collision_after_the_tick_is_rejected() {
        let error = level_prices(Spacing::Geometric, 1_000, 2_000, 4, 1_000).unwrap_err();
        assert!(matches!(error, ExchangeError::InvalidParameter { .. }));
    }

    #[test]
    fn no_sell_when_bought_equals_sold() {
        assert_eq!(sell_quantity(0, 0, 0), None);
        assert_eq!(sell_quantity(5, 5, 1), None);
        assert_eq!(sell_quantity(5, 4, 1), Some(1));
    }

    #[test]
    fn plan_locks_quote_for_levels_under_the_reference() {
        let config = GridConfig {
            lower_price: 8_000,
            upper_price: 12_000,
            levels: 3,
            quote_budget: 16_000,
            spacing: Spacing::Arithmetic,
        };
        let plan = plan(&config, 1_000, 1, 1, 0, 10_000).unwrap();
        assert_eq!(plan.buys.len(), 1);
        assert_eq!(plan.buys[0].size, 2);
        assert_eq!(plan.quote_each, 16_000);
        assert_eq!(plan.max_quote_locked, 16_000);
    }
}
