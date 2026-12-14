use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::db::AccountRow;
use crate::models::domain::{Account, AccountStatus};
use crate::venue;

const ACCOUNT_COLUMNS: &str =
    "id, venue_id, signing_address, created_at, status::TEXT AS status, party_id, investor_class::TEXT AS investor_class, close_only, kind::TEXT AS kind";

/// Stable id for a signing address on the process venue.
pub fn account_id_for(signing_address: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!(
            "exchange:{}:{}",
            venue::id(),
            signing_address.to_ascii_lowercase()
        )
        .as_bytes(),
    )
}

impl Db {
    /// `internal` opens accounts `approved` without a party, as in phase A.
    /// `vn` opens them `draft`; only `apply_account_status` moves them on.
    pub async fn get_or_create_account(&self, signing_address: &str) -> Result<(Account, bool)> {
        let signing_address = signing_address.to_ascii_lowercase();
        let id = account_id_for(&signing_address);
        let status = if venue::is_internal() {
            AccountStatus::Approved
        } else {
            AccountStatus::Draft
        };
        let inserted = sqlx::query(
            r#"
            INSERT INTO accounts (id, venue_id, signing_address, status)
            VALUES ($1, $2, $3, $4::account_status)
            ON CONFLICT (venue_id, signing_address) DO NOTHING
            "#,
        )
        .bind(id)
        .bind(venue::id())
        .bind(&signing_address)
        .bind(status.as_str())
        .execute(&self.postgres)
        .await?;
        let created = inserted.rows_affected() > 0;
        if created {
            self.audit(
                Some(id),
                "account_opened",
                None,
                serde_json::json!({ "signing_address": signing_address }),
            )
            .await?;
        }
        let account = self.get_account_by_address(&signing_address).await?;
        Ok((account, created))
    }

    /// Staff-driven status change. The database function enforces every transition rule.
    pub async fn apply_account_status(
        &self,
        account_id: Uuid,
        status: AccountStatus,
        staff_id: Uuid,
        reason: Option<&str>,
    ) -> Result<()> {
        sqlx::query("SELECT apply_account_status($1, $2::account_status, $3, $4)")
            .bind(account_id)
            .bind(status.as_str())
            .bind(staff_id)
            .bind(reason)
            .execute(&self.postgres)
            .await
            .map_err(ExchangeError::from_raised)?;
        self.forget_account_sessions(account_id).await;
        Ok(())
    }

    pub async fn get_account(&self, id: Uuid) -> Result<Account> {
        let row = sqlx::query_as::<_, AccountRow>(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE id = $1 AND venue_id = $2"
        ))
        .bind(id)
        .bind(venue::id())
        .fetch_one(&self.postgres)
        .await?;
        Ok(row.into())
    }

    pub async fn get_account_by_address(&self, signing_address: &str) -> Result<Account> {
        let row = sqlx::query_as::<_, AccountRow>(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE venue_id = $1 AND signing_address = $2"
        ))
        .bind(venue::id())
        .bind(signing_address.to_ascii_lowercase())
        .fetch_one(&self.postgres)
        .await?;
        Ok(row.into())
    }

    pub async fn list_accounts(&self) -> Result<Vec<Account>> {
        let rows = sqlx::query_as::<_, AccountRow>(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE venue_id = $1 ORDER BY created_at, id"
        ))
        .bind(venue::id())
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn find_account_by_address(&self, signing_address: &str) -> Result<Option<Account>> {
        let row = sqlx::query_as::<_, AccountRow>(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE venue_id = $1 AND signing_address = $2"
        ))
        .bind(venue::id())
        .bind(signing_address.to_ascii_lowercase())
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row.map(Into::into))
    }

    /// Beneficial-owner keys for related-party matching. Empty for accounts without a party.
    pub async fn account_match_keys(&self, account_id: Uuid) -> Result<Vec<Vec<u8>>> {
        let keys = sqlx::query_scalar(
            "SELECT owner_hmac FROM account_match_keys WHERE account_id = $1 ORDER BY owner_hmac",
        )
        .bind(account_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(keys)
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
