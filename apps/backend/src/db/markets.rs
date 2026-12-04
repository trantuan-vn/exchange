use bigdecimal::BigDecimal;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::db::MarketRow;
use crate::models::domain::Market;
fn market_from_row(row: &MarketRow) -> Market {
    row.clone().into()
}

impl Db {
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
    ) -> Result<Market> {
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
        let row = sqlx::query_as::<_, MarketRow>(
            r#"
            INSERT INTO markets (
                id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
                maker_fee_bps, taker_fee_bps, max_slippage_bps
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
                      maker_fee_bps, taker_fee_bps, max_slippage_bps
            "#,
        )
        .bind(&id)
        .bind(&base_ticker)
        .bind(&quote_ticker)
        .bind(BigDecimal::from(tick_size))
        .bind(BigDecimal::from(lot_size))
        .bind(BigDecimal::from(min_size))
        .bind(maker_fee_bps)
        .bind(taker_fee_bps)
        .bind(max_slippage_bps)
        .fetch_one(&self.postgres)
        .await
        .map_err(|error| match error {
            sqlx::Error::Database(db_err) if db_err.constraint().is_some() => {
                ExchangeError::MarketAlreadyExists { market_id: id }
            }
            other => ExchangeError::Database(other),
        })?;
        Ok(market_from_row(&row))
    }

    pub async fn get_market(&self, market_id: &str) -> Result<Market> {
        let row = sqlx::query_as::<_, MarketRow>(
            r#"
            SELECT id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
                   maker_fee_bps, taker_fee_bps, max_slippage_bps
            FROM markets
            WHERE id = $1
            "#,
        )
        .bind(market_id)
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

    pub async fn list_markets(&self) -> Result<Vec<Market>> {
        let rows = sqlx::query_as::<_, MarketRow>(
            r#"
            SELECT id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
                   maker_fee_bps, taker_fee_bps, max_slippage_bps
            FROM markets
            ORDER BY id
            "#,
        )
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows.iter().map(market_from_row).collect())
    }
}
