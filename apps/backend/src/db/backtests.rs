//! Backtest runs. The request and result hold no secrets.

use serde_json::Value;
use sqlx::Row;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::venue;

#[derive(Clone, Debug)]
pub struct BacktestRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub request: Value,
    pub status: String,
    pub result: Option<Value>,
    pub error_code: Option<String>,
}

const BACKTEST_COLUMNS: &str = "id, account_id, request, status, result, error_code";

fn backtest_from_row(row: &sqlx::postgres::PgRow) -> Result<BacktestRow> {
    Ok(BacktestRow {
        id: row.try_get("id")?,
        account_id: row.try_get("account_id")?,
        request: row.try_get("request")?,
        status: row.try_get("status")?,
        result: row.try_get("result")?,
        error_code: row.try_get("error_code")?,
    })
}

impl Db {
    pub async fn insert_backtest(
        &self,
        id: Uuid,
        account_id: Uuid,
        request: &Value,
        status: &str,
        result: Option<&Value>,
        error_code: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO bot_backtests (id, account_id, request, status, result, error_code) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(account_id)
        .bind(request)
        .bind(status)
        .bind(result)
        .bind(error_code)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn backtest(&self, id: Uuid) -> Result<Option<BacktestRow>> {
        let row = sqlx::query(&format!(
            "SELECT {BACKTEST_COLUMNS} FROM bot_backtests WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(&self.postgres)
        .await?;
        row.as_ref().map(backtest_from_row).transpose()
    }

    /// Missing and someone else's run are both absent.
    pub async fn backtest_for_account(&self, id: Uuid, account_id: Uuid) -> Result<BacktestRow> {
        match self.backtest(id).await? {
            Some(row) if row.account_id == account_id => Ok(row),
            _ => Err(ExchangeError::BotNotFound),
        }
    }

    /// Oldest `running` rows of accounts on this venue.
    pub async fn list_running_backtests(&self, limit: i64) -> Result<Vec<Uuid>> {
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT b.id FROM bot_backtests b \
             JOIN accounts a ON a.id = b.account_id \
             WHERE b.status = 'running' AND a.venue_id = $1 \
             ORDER BY b.created_at ASC, b.id ASC \
             LIMIT $2",
        )
        .bind(venue::id())
        .bind(limit)
        .fetch_all(&self.postgres)
        .await?;
        Ok(ids)
    }

    /// Only a `running` row moves. A second writer finds nothing to update.
    pub async fn complete_backtest(
        &self,
        id: Uuid,
        status: &str,
        result: Option<&Value>,
        error_code: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE bot_backtests SET status = $2, result = $3, error_code = $4 \
             WHERE id = $1 AND status = 'running'",
        )
        .bind(id)
        .bind(status)
        .bind(result)
        .bind(error_code)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }
}
