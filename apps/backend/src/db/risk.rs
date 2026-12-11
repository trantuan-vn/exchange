//! Venue caps and the tighter limits a customer may store.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::venue;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RiskCaps {
    pub max_order_quote: u128,
    pub max_open_orders: i32,
    pub max_orders_per_minute: i32,
    pub max_daily_loss_quote: u128,
    pub price_band_bps: i32,
    pub api_read_per_10s: i32,
    pub api_trade_per_10s: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountRiskLimits {
    pub max_order_quote: Option<u128>,
    pub max_open_orders: Option<i32>,
    pub max_orders_per_minute: Option<i32>,
    pub max_daily_loss_quote: Option<u128>,
    pub price_band_bps: Option<i32>,
    pub api_read_per_10s: Option<i32>,
    pub api_trade_per_10s: Option<i32>,
}

/// Customer nulls keep the venue cap. A stored customer value cannot loosen the venue cap.
pub fn effective_caps(venue: &RiskCaps, account: &AccountRiskLimits) -> RiskCaps {
    RiskCaps {
        max_order_quote: tighten_u128(venue.max_order_quote, account.max_order_quote),
        max_open_orders: tighten_i32(venue.max_open_orders, account.max_open_orders),
        max_orders_per_minute: tighten_i32(
            venue.max_orders_per_minute,
            account.max_orders_per_minute,
        ),
        max_daily_loss_quote: tighten_u128(
            venue.max_daily_loss_quote,
            account.max_daily_loss_quote,
        ),
        price_band_bps: tighten_i32(venue.price_band_bps, account.price_band_bps),
        api_read_per_10s: tighten_i32(venue.api_read_per_10s, account.api_read_per_10s),
        api_trade_per_10s: tighten_i32(venue.api_trade_per_10s, account.api_trade_per_10s),
    }
}

fn tighten_u128(venue: u128, account: Option<u128>) -> u128 {
    account.map(|value| venue.min(value)).unwrap_or(venue)
}

fn tighten_i32(venue: i32, account: Option<i32>) -> i32 {
    account.map(|value| venue.min(value)).unwrap_or(venue)
}

const CAP_SQL: &str = "\
    SELECT v.max_order_quote::text AS v_max_order_quote, \
           v.max_open_orders AS v_max_open_orders, \
           v.max_orders_per_minute AS v_max_orders_per_minute, \
           v.max_daily_loss_quote::text AS v_max_daily_loss_quote, \
           v.price_band_bps AS v_price_band_bps, \
           v.api_read_per_10s AS v_api_read_per_10s, \
           v.api_trade_per_10s AS v_api_trade_per_10s, \
           a.max_order_quote::text AS a_max_order_quote, \
           a.max_open_orders AS a_max_open_orders, \
           a.max_orders_per_minute AS a_max_orders_per_minute, \
           a.max_daily_loss_quote::text AS a_max_daily_loss_quote, \
           a.price_band_bps AS a_price_band_bps, \
           a.api_read_per_10s AS a_api_read_per_10s, \
           a.api_trade_per_10s AS a_api_trade_per_10s \
    FROM venue_risk_caps v \
    LEFT JOIN account_risk_limits a ON a.account_id = $2 \
    WHERE v.venue_id = $1";

impl Db {
    pub async fn risk_caps_for(&self, account_id: Uuid) -> Result<(RiskCaps, AccountRiskLimits)> {
        let row = sqlx::query(CAP_SQL)
            .bind(venue::id())
            .bind(account_id)
            .fetch_optional(&self.postgres)
            .await?;
        let Some(row) = row else {
            return Err(ExchangeError::RiskCapMissing);
        };
        use sqlx::Row;
        let venue_caps = RiskCaps {
            max_order_quote: parse_u128(row.try_get("v_max_order_quote")?)?,
            max_open_orders: row.try_get("v_max_open_orders")?,
            max_orders_per_minute: row.try_get("v_max_orders_per_minute")?,
            max_daily_loss_quote: parse_u128(row.try_get("v_max_daily_loss_quote")?)?,
            price_band_bps: row.try_get("v_price_band_bps")?,
            api_read_per_10s: row.try_get("v_api_read_per_10s")?,
            api_trade_per_10s: row.try_get("v_api_trade_per_10s")?,
        };
        let account = AccountRiskLimits {
            max_order_quote: optional_u128(row.try_get("a_max_order_quote")?)?,
            max_open_orders: row.try_get("a_max_open_orders")?,
            max_orders_per_minute: row.try_get("a_max_orders_per_minute")?,
            max_daily_loss_quote: optional_u128(row.try_get("a_max_daily_loss_quote")?)?,
            price_band_bps: row.try_get("a_price_band_bps")?,
            api_read_per_10s: row.try_get("a_api_read_per_10s")?,
            api_trade_per_10s: row.try_get("a_api_trade_per_10s")?,
        };
        Ok((venue_caps, account))
    }

    pub async fn effective_risk_caps(&self, account_id: Uuid) -> Result<RiskCaps> {
        let (venue_caps, account) = self.risk_caps_for(account_id).await?;
        Ok(effective_caps(&venue_caps, &account))
    }

    pub async fn upsert_account_risk_limits(
        &self,
        account_id: Uuid,
        limits: &AccountRiskLimits,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO account_risk_limits (
                account_id, max_order_quote, max_open_orders, max_orders_per_minute,
                max_daily_loss_quote, price_band_bps, api_read_per_10s, api_trade_per_10s, updated_at
            )
            VALUES (
                $1, $2::numeric, $3, $4, $5::numeric, $6, $7, $8, CURRENT_TIMESTAMP
            )
            ON CONFLICT (account_id) DO UPDATE SET
                max_order_quote = EXCLUDED.max_order_quote,
                max_open_orders = EXCLUDED.max_open_orders,
                max_orders_per_minute = EXCLUDED.max_orders_per_minute,
                max_daily_loss_quote = EXCLUDED.max_daily_loss_quote,
                price_band_bps = EXCLUDED.price_band_bps,
                api_read_per_10s = EXCLUDED.api_read_per_10s,
                api_trade_per_10s = EXCLUDED.api_trade_per_10s,
                updated_at = CURRENT_TIMESTAMP
            "#,
        )
        .bind(account_id)
        .bind(limits.max_order_quote.map(|value| value.to_string()))
        .bind(limits.max_open_orders)
        .bind(limits.max_orders_per_minute)
        .bind(limits.max_daily_loss_quote.map(|value| value.to_string()))
        .bind(limits.price_band_bps)
        .bind(limits.api_read_per_10s)
        .bind(limits.api_trade_per_10s)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn count_open_orders(&self, account_id: Uuid) -> Result<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM orders WHERE account_id = $1 AND status IN ('pending', 'partially_filled')",
        )
        .bind(account_id)
        .fetch_one(&self.postgres)
        .await?;
        Ok(count)
    }

    pub async fn count_received_places(
        &self,
        account_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<i64> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM engine_events \
             WHERE account_id = $1 AND kind = 'place' AND state = 'received' AND created_at >= $2",
        )
        .bind(account_id)
        .bind(since)
        .fetch_one(&self.postgres)
        .await?;
        Ok(count)
    }

    /// Last match price, or the latest 1m close when the market has not traded.
    pub async fn reference_price(&self, market_id: &str) -> Result<Option<u128>> {
        let price: Option<String> = sqlx::query_scalar(
            "SELECT price::text FROM trades WHERE market_id = $1 ORDER BY timestamp DESC, id DESC LIMIT 1",
        )
        .bind(market_id)
        .fetch_optional(&self.postgres)
        .await?;
        if let Some(price) = price {
            return Ok(Some(parse_u128(price)?));
        }
        match self.last_minute_close(market_id).await {
            Ok(close) => Ok(close),
            Err(error) => {
                log::warn!("1m candle reference unavailable for {market_id}: {error}");
                Ok(None)
            }
        }
    }

    /// Realized `user_bot` losses since `day_start`. Positive quote atoms.
    pub async fn daily_loss_quote(
        &self,
        account_id: Uuid,
        day_start: DateTime<Utc>,
    ) -> Result<u128> {
        let loss: String = sqlx::query_scalar(
            "SELECT COALESCE(SUM(-closed_quote_pnl), 0)::text \
             FROM user_bot_pnl \
             WHERE account_id = $1 AND closed_quote_pnl < 0 AND at >= $2",
        )
        .bind(account_id)
        .bind(day_start)
        .fetch_one(&self.postgres)
        .await?;
        parse_u128(loss)
    }
}

pub fn parse_u128(value: String) -> Result<u128> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ExchangeError::InvalidParameter {
            message: "risk limit must be an integer".to_string(),
        });
    }
    value.parse().map_err(|_| ExchangeError::InvalidParameter {
        message: "risk limit must be an integer".to_string(),
    })
}

fn optional_u128(value: Option<String>) -> Result<Option<u128>> {
    value.map(parse_u128).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn venue() -> RiskCaps {
        RiskCaps {
            max_order_quote: 100,
            max_open_orders: 50,
            max_orders_per_minute: 30,
            max_daily_loss_quote: 10,
            price_band_bps: 500,
            api_read_per_10s: 200,
            api_trade_per_10s: 100,
        }
    }

    #[test]
    fn effective_limit_keeps_the_tighter_value() {
        let account = AccountRiskLimits {
            max_order_quote: Some(40),
            max_open_orders: None,
            api_trade_per_10s: Some(10),
            ..AccountRiskLimits::default()
        };
        let effective = effective_caps(&venue(), &account);
        assert_eq!(effective.max_order_quote, 40);
        assert_eq!(effective.max_open_orders, 50);
        assert_eq!(effective.api_trade_per_10s, 10);
        let loose = AccountRiskLimits {
            max_order_quote: Some(500),
            price_band_bps: Some(900),
            ..AccountRiskLimits::default()
        };
        let effective = effective_caps(&venue(), &loose);
        assert_eq!(effective.max_order_quote, 100);
        assert_eq!(effective.price_band_bps, 500);
    }
}
