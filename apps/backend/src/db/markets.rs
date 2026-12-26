use bigdecimal::BigDecimal;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::db::MarketRow;
use crate::models::domain::{InvestorScope, Market, MarketStatus};
use crate::venue;

const MARKET_COLUMNS: &str = "id, base_ticker, quote_ticker, tick_size, lot_size, min_size, \
     maker_fee_bps, taker_fee_bps, max_slippage_bps, venue_id, \
     investor_scope::TEXT AS investor_scope, status::TEXT AS status, listing_notice_id";

const MARKET_LIVE: &str = "m.id, m.base_ticker, m.quote_ticker, \
     COALESCE(p.tick_size, m.tick_size) AS tick_size, \
     COALESCE(p.lot_size, m.lot_size) AS lot_size, \
     COALESCE(p.min_size, m.min_size) AS min_size, \
     m.maker_fee_bps, m.taker_fee_bps, m.max_slippage_bps, m.venue_id, \
     m.investor_scope::TEXT AS investor_scope, m.status::TEXT AS status, m.listing_notice_id";

const MARKET_LIVE_FROM: &str = "FROM markets m \
     LEFT JOIN LATERAL ( \
         SELECT tick_size, lot_size, min_size FROM market_param_events \
         WHERE market_id = m.id AND effective_at <= NOW() \
         ORDER BY effective_at DESC LIMIT 1 \
     ) p ON TRUE";

fn market_from_row(row: &MarketRow) -> Market {
    row.clone().into()
}

impl Db {
    /// `vn` requires an explicit `investor_scope` and opens the market `pending_notice`.
    /// `internal` defaults to `any_verified` and opens it `trading`, as in phase A.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_market(
        &self,
        base_ticker: String,
        quote_ticker: String,
        tick_size: u128,
        lot_size: u128,
        min_size: u128,
        maker_fee_bps: i32,
        taker_fee_bps: i32,
        max_slippage_bps: i32,
        investor_scope: Option<InvestorScope>,
    ) -> Result<Market> {
        let (investor_scope, status) = if !venue::is_internal() {
            let scope = investor_scope.ok_or_else(|| ExchangeError::InvalidParameter {
                message: "investor_scope is required on venue vn".to_string(),
            })?;
            (scope, MarketStatus::PendingNotice)
        } else {
            (investor_scope.unwrap_or_default(), MarketStatus::Trading)
        };

        self.get_token(&base_ticker)
            .await
            .map_err(|_| ExchangeError::TokenNotFound {
                ticker: base_ticker.clone(),
            })?;
        self.get_token(&quote_ticker)
            .await
            .map_err(|_| ExchangeError::TokenNotFound {
                ticker: quote_ticker.clone(),
            })?;

        let id = format!("{}/{}", base_ticker, quote_ticker);
        let row = sqlx::query_as::<_, MarketRow>(&format!(
            r#"
            INSERT INTO markets (
                id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
                maker_fee_bps, taker_fee_bps, max_slippage_bps,
                venue_id, investor_scope, status
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::investor_scope, $12::market_status)
            RETURNING {MARKET_COLUMNS}
            "#
        ))
        .bind(&id)
        .bind(&base_ticker)
        .bind(&quote_ticker)
        .bind(BigDecimal::from(tick_size))
        .bind(BigDecimal::from(lot_size))
        .bind(BigDecimal::from(min_size))
        .bind(maker_fee_bps)
        .bind(taker_fee_bps)
        .bind(max_slippage_bps)
        .bind(venue::id())
        .bind(investor_scope.as_str())
        .bind(status.as_str())
        .fetch_one(&self.postgres)
        .await
        .map_err(|error| match error {
            sqlx::Error::Database(ref db_err) if db_err.constraint().is_some() => {
                ExchangeError::MarketAlreadyExists { market_id: id }
            }
            other => ExchangeError::from_raised(other),
        })?;
        Ok(market_from_row(&row))
    }

    pub async fn get_market(&self, market_id: &str) -> Result<Market> {
        let row = sqlx::query_as::<_, MarketRow>(&format!(
            "SELECT {MARKET_LIVE} {MARKET_LIVE_FROM} WHERE m.id = $1 AND m.venue_id = $2"
        ))
        .bind(market_id)
        .bind(venue::id())
        .fetch_one(&self.postgres)
        .await
        .map_err(|error| match error {
            sqlx::Error::RowNotFound => ExchangeError::MarketNotFound {
                market_id: market_id.to_string(),
            },
            other => ExchangeError::Database(other),
        })?;
        Ok(market_from_row(&row))
    }

    /// Record the reference of the notice sent for this market and point the market at it.
    pub async fn insert_listing_notice(&self, market_id: &str, reference: &str) -> Result<Uuid> {
        let market = self.get_market(market_id).await?;
        let mut tx = self.begin_transaction().await?;
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO listing_notices (venue_id, market_id, reference)
            VALUES ($1, $2, $3)
            RETURNING id
            "#,
        )
        .bind(&market.venue_id)
        .bind(&market.id)
        .bind(reference)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("UPDATE markets SET listing_notice_id = $1 WHERE id = $2 AND venue_id = $3")
            .bind(id)
            .bind(&market.id)
            .bind(&market.venue_id)
            .execute(&mut *tx)
            .await
            .map_err(ExchangeError::from_raised)?;
        tx.commit().await.map_err(ExchangeError::from_raised)?;
        Ok(id)
    }

    /// A `vn` market moves to `trading` only once it has a listing notice. Open orders are untouched.
    pub async fn set_market_status(&self, market_id: &str, status: MarketStatus) -> Result<Market> {
        let market = self.get_market(market_id).await?;
        let row = sqlx::query_as::<_, MarketRow>(&format!(
            r#"
            UPDATE markets
            SET status = $3::market_status
            WHERE id = $1 AND venue_id = $2
              AND ($3::text <> 'trading' OR venue_id <> 'vn' OR listing_notice_id IS NOT NULL)
            RETURNING {MARKET_COLUMNS}
            "#
        ))
        .bind(&market.id)
        .bind(&market.venue_id)
        .bind(status.as_str())
        .fetch_optional(&self.postgres)
        .await
        .map_err(ExchangeError::from_raised)?;
        if row.is_none() {
            return Err(ExchangeError::InvalidParameter {
                message: format!("market {market_id} needs a listing notice before trading"),
            });
        }
        self.get_market(market_id).await
    }

    pub async fn list_markets(&self) -> Result<Vec<Market>> {
        let rows = sqlx::query_as::<_, MarketRow>(&format!(
            "SELECT {MARKET_LIVE} {MARKET_LIVE_FROM} WHERE m.venue_id = $1 AND current_user = 'replica_reader' ORDER BY m.id"
        ))
        .bind(venue::id())
        .fetch_all(&self.replica)
        .await?;
        Ok(rows.iter().map(market_from_row).collect())
    }
}
