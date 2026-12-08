use chrono::Utc;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::Result;
use crate::models::db::BalanceRow;
use crate::models::domain::Balance;

impl Db {
    pub async fn get_balance(&self, account_id: Uuid, token_ticker: &str) -> Result<Balance> {
        let row = sqlx::query_as::<_, BalanceRow>(
            r#"
            SELECT account_id, token_ticker, available, locked, withdrawing, updated_at
            FROM balance_projections
            WHERE account_id = $1 AND token_ticker = $2
            "#,
        )
        .bind(account_id)
        .bind(token_ticker)
        .fetch_optional(&self.postgres)
        .await?;

        Ok(row.map(Into::into).unwrap_or(Balance {
            account_id,
            token_ticker: token_ticker.to_string(),
            available: 0,
            locked: 0,
            withdrawing: 0,
            updated_at: Utc::now(),
        }))
    }

    pub async fn list_balances(&self, account_id: Uuid) -> Result<Vec<Balance>> {
        let rows = sqlx::query_as::<_, BalanceRow>(
            r#"
            SELECT account_id, token_ticker, available, locked, withdrawing, updated_at
            FROM balance_projections
            WHERE account_id = $1
            ORDER BY token_ticker
            "#,
        )
        .bind(account_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }
}
