//! DCA slice budget. Each slice is a limit buy. The scheduler never sends a market order.

use crate::errors::ExchangeError;
use crate::strategy::grid::{limit_size, parse_u128};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DcaConfig {
    pub quote_per_slice: u128,
    pub interval_seconds: i64,
    pub max_quote_total: u128,
    pub ceiling_price: Option<u128>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DcaPlan {
    pub slice_count: i64,
    pub max_quote_locked: u128,
    /// Price used to prove the slice still clears `min_size` at configuration time.
    pub sample_price: u128,
    pub sample_size: u128,
}

pub fn parse_config(value: &serde_json::Value) -> Result<DcaConfig, ExchangeError> {
    let ceiling = match value.get("ceiling_price") {
        None | Some(serde_json::Value::Null) => None,
        Some(other) => Some(parse_u128(Some(other), "ceiling_price")?),
    };
    Ok(DcaConfig {
        quote_per_slice: parse_u128(value.get("quote_per_slice"), "quote_per_slice")?,
        interval_seconds: parse_i64(value.get("interval_seconds"), "interval_seconds")?,
        max_quote_total: parse_u128(value.get("max_quote_total"), "max_quote_total")?,
        ceiling_price: ceiling,
    })
}

pub fn canonical(config: &DcaConfig) -> serde_json::Value {
    serde_json::json!({
        "quote_per_slice": config.quote_per_slice.to_string(),
        "interval_seconds": config.interval_seconds.to_string(),
        "max_quote_total": config.max_quote_total.to_string(),
        "ceiling_price": config.ceiling_price.map(|price| price.to_string()),
    })
}

pub fn plan(
    config: &DcaConfig,
    tick: u128,
    lot: u128,
    min_size: u128,
    base_decimals: u8,
    reference: u128,
) -> Result<DcaPlan, ExchangeError> {
    if config.quote_per_slice == 0 {
        return Err(invalid("quote_per_slice must be positive"));
    }
    if config.interval_seconds < 3_600 {
        return Err(invalid("interval_seconds must be at least 3600"));
    }
    if config.max_quote_total < config.quote_per_slice
        || config.max_quote_total % config.quote_per_slice != 0
    {
        return Err(invalid(
            "max_quote_total must be a multiple of quote_per_slice",
        ));
    }
    let slice_count = i64::try_from(config.max_quote_total / config.quote_per_slice)
        .map_err(|_| invalid("too many slices"))?;
    if slice_count > 10_000 {
        return Err(invalid("too many slices"));
    }
    if tick == 0 || lot == 0 || reference == 0 {
        return Err(invalid("market and reference price must be positive"));
    }
    if let Some(ceiling) = config.ceiling_price {
        if ceiling == 0 || ceiling % tick != 0 {
            return Err(invalid("ceiling_price must match the tick"));
        }
    }
    let sample_price = place_price(reference, config.ceiling_price);
    if sample_price == 0 || sample_price % tick != 0 {
        return Err(invalid("slice price must match the tick"));
    }
    let sample_size = limit_size(config.quote_per_slice, sample_price, base_decimals)?;
    if sample_size < min_size || sample_size % lot != 0 {
        return Err(invalid(
            "a DCA slice is below the minimum size or off the lot",
        ));
    }
    Ok(DcaPlan {
        slice_count,
        max_quote_locked: config.max_quote_total,
        sample_price,
        sample_size,
    })
}

pub fn place_price(reference: u128, ceiling: Option<u128>) -> u128 {
    match ceiling {
        Some(ceiling) if ceiling < reference => ceiling,
        _ => reference,
    }
}

fn parse_i64(value: Option<&serde_json::Value>, field: &str) -> Result<i64, ExchangeError> {
    let parsed = parse_u128(value, field)?;
    i64::try_from(parsed).map_err(|_| invalid(&format!("{field} is out of range")))
}

fn invalid(message: &str) -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> DcaConfig {
        DcaConfig {
            quote_per_slice: 100,
            interval_seconds: 3_600,
            max_quote_total: 300,
            ceiling_price: None,
        }
    }

    #[test]
    fn interval_under_an_hour_is_rejected() {
        let mut config = config();
        config.interval_seconds = 3_599;
        assert!(plan(&config, 1, 1, 1, 0, 100).is_err());
    }

    #[test]
    fn total_must_be_a_multiple_of_the_slice() {
        let mut config = config();
        config.max_quote_total = 250;
        assert!(plan(&config, 1, 1, 1, 0, 100).is_err());
    }

    #[test]
    fn ceiling_caps_the_sample_price() {
        let mut config = config();
        config.ceiling_price = Some(80);
        let plan = plan(&config, 1, 1, 1, 0, 100).unwrap();
        assert_eq!(plan.sample_price, 80);
        assert_eq!(plan.slice_count, 3);
        assert_eq!(plan.max_quote_locked, 300);
    }
}
