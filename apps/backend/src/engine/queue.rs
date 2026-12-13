//! Admission for one market queue. Account caps do not shed the market.

use crate::errors::ExchangeError;

/// First values in `scale-policy`. Prod injects the ConfigMap; local and lab use these.
pub const CUSTOMER_PLACES: usize = 32;
pub const HOUSE_PLACES: usize = 128;
pub const MARKET_COMMANDS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueLimits {
    pub customer_places: usize,
    pub house_places: usize,
    pub market_commands: usize,
}

impl QueueLimits {
    pub fn from_env() -> Self {
        Self {
            customer_places: env_usize("account_queue_customer", CUSTOMER_PLACES),
            house_places: env_usize("account_queue_house", HOUSE_PLACES),
            market_commands: env_usize("market_queue_cap", MARKET_COMMANDS).max(1),
        }
    }
}

impl Default for QueueLimits {
    fn default() -> Self {
        Self::from_env()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Accept,
    AccountQueue,
    QueueFull,
    Shed,
}

impl Decision {
    pub fn error(self) -> Option<ExchangeError> {
        match self {
            Decision::Accept => None,
            Decision::AccountQueue => Some(ExchangeError::AccountQueue),
            Decision::QueueFull => Some(ExchangeError::QueueFull),
            Decision::Shed => Some(ExchangeError::Shed),
        }
    }
}

/// `place` is a new order. Cancels skip the account cap and skip `SHED`.
/// An account that is over its own cap is `ACCOUNT_QUEUE` even when the market is also tight.
pub fn decide(
    place: bool,
    house: bool,
    account_places: usize,
    market_len: usize,
    predicted: usize,
    limits: QueueLimits,
) -> Decision {
    if place {
        let cap = if house {
            limits.house_places
        } else {
            limits.customer_places
        };
        if account_places >= cap {
            return Decision::AccountQueue;
        }
    }
    if market_len >= limits.market_commands {
        return Decision::QueueFull;
    }
    if place && predicted.saturating_mul(10) >= limits.market_commands.saturating_mul(7) {
        return Decision::Shed;
    }
    Decision::Accept
}

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> QueueLimits {
        QueueLimits {
            customer_places: 32,
            house_places: 128,
            market_commands: 100,
        }
    }

    #[test]
    fn customer_cap_does_not_shed_the_market() {
        let limits = limits();
        assert_eq!(
            decide(true, false, 32, 32, 32, limits),
            Decision::AccountQueue
        );
        assert_eq!(decide(true, false, 0, 32, 32, limits), Decision::Accept);
    }

    #[test]
    fn house_fund_is_separate() {
        let limits = limits();
        assert_eq!(decide(true, true, 32, 32, 32, limits), Decision::Accept);
        assert_eq!(
            decide(true, true, 128, 128, 128, limits),
            Decision::AccountQueue
        );
    }

    #[test]
    fn cancel_skips_account_cap_and_shed() {
        let limits = limits();
        assert_eq!(decide(false, false, 32, 10, 90, limits), Decision::Accept);
        assert_eq!(decide(false, false, 0, 100, 0, limits), Decision::QueueFull);
    }

    #[test]
    fn full_market_is_queue_full_before_shed() {
        let limits = limits();
        assert_eq!(
            decide(true, false, 0, 100, 200, limits),
            Decision::QueueFull
        );
    }

    #[test]
    fn predicted_seventy_percent_sheds_places_only() {
        let limits = limits();
        assert_eq!(decide(true, false, 0, 10, 70, limits), Decision::Shed);
        assert_eq!(decide(true, false, 0, 10, 69, limits), Decision::Accept);
        assert_eq!(decide(false, false, 0, 10, 70, limits), Decision::Accept);
    }
}
