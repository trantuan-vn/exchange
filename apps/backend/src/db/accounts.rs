use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::Result;
use crate::models::db::AccountRow;
use crate::models::domain::Account;

pub const VENUE_ID: &str = "internal";

/// Stable id for a signing address on the internal venue.
pub fn account_id_for(signing_address: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("exchange:{VENUE_ID}:{}", signing_address.to_ascii_lowercase()).as_bytes(),
    )
}

impl Db {
    pub async fn get_or_create_account(&self, signing_address: &str) -> Result<(Account, bool)> {
        let signing_address = signing_address.to_ascii_lowercase();
        let id = account_id_for(&signing_address);
        let inserted = sqlx::query(
            r#"
            INSERT INTO accounts (id, venue_id, signing_address)
            VALUES ($1, $2, $3)
            ON CONFLICT (venue_id, signing_address) DO NOTHING
            "#,
        )
        .bind(id)
        .bind(VENUE_ID)
        .bind(&signing_address)
        .execute(&self.postgres)
        .await?;
        let created = inserted.rows_affected() > 0;
        if created {
            self.audit(Some(id), "account_opened", None, serde_json::json!({ "signing_address": signing_address }))
                .await?;
        }
        let account = self.get_account_by_address(&signing_address).await?;
        Ok((account, created))
    }

    pub async fn get_account(&self, id: Uuid) -> Result<Account> {
        let row = sqlx::query_as::<_, AccountRow>(
            r#"
            SELECT id, venue_id, signing_address, created_at
            FROM accounts
            WHERE id = $1 AND venue_id = $2
            "#,
        )
        .bind(id)
        .bind(VENUE_ID)
        .fetch_one(&self.postgres)
        .await?;
        Ok(row.into())
    }

    pub async fn get_account_by_address(&self, signing_address: &str) -> Result<Account> {
        let row = sqlx::query_as::<_, AccountRow>(
            r#"
            SELECT id, venue_id, signing_address, created_at
            FROM accounts
            WHERE venue_id = $1 AND signing_address = $2
            "#,
        )
        .bind(VENUE_ID)
        .bind(signing_address.to_ascii_lowercase())
        .fetch_one(&self.postgres)
        .await?;
        Ok(row.into())
    }

    pub async fn list_accounts(&self) -> Result<Vec<Account>> {
        let rows = sqlx::query_as::<_, AccountRow>(
            r#"
            SELECT id, venue_id, signing_address, created_at
            FROM accounts
            WHERE venue_id = $1
            ORDER BY created_at, id
            "#,
        )
        .bind(VENUE_ID)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn find_account_by_address(&self, signing_address: &str) -> Result<Option<Account>> {
        let row = sqlx::query_as::<_, AccountRow>(
            r#"
            SELECT id, venue_id, signing_address, created_at
            FROM accounts
            WHERE venue_id = $1 AND signing_address = $2
            "#,
        )
        .bind(VENUE_ID)
        .bind(signing_address.to_ascii_lowercase())
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row.map(Into::into))
    }

    pub async fn audit(
        &self,
        actor_account_id: Option<Uuid>,
        action: &str,
        ip: Option<&str>,
        detail: serde_json::Value,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO audit_log (actor_account_id, action, ip, detail)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(actor_account_id)
        .bind(action)
        .bind(ip)
        .bind(detail)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }
}

pub fn session_expiry(now: DateTime<Utc>) -> DateTime<Utc> {
    now + chrono::Duration::hours(12)
}

pub fn nonce_expiry(now: DateTime<Utc>) -> DateTime<Utc> {
    now + chrono::Duration::minutes(10)
}
