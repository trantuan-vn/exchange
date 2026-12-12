//! API key rows. The plaintext secret is never stored and never selected into logs.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::Result;
use crate::venue;

const KEY_RETURNING: &str = "\
    id, account_id, venue_id, label, key_id, secret_ciphertext, \
    can_read, can_trade, ip_allowlist::text[] AS ip_allowlist, \
    created_at, revoked_at, last_used_at";

#[derive(sqlx::FromRow)]
pub struct ApiKeyRecord {
    pub id: Uuid,
    pub account_id: Uuid,
    pub venue_id: String,
    pub label: String,
    pub key_id: String,
    pub secret_ciphertext: Vec<u8>,
    pub can_read: bool,
    pub can_trade: bool,
    pub ip_allowlist: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
pub struct ApiKeyPublicRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub label: String,
    pub key_id: String,
    pub can_read: bool,
    pub can_trade: bool,
    pub ip_allowlist: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}

impl Db {
    pub async fn insert_api_key(
        &self,
        id: Uuid,
        account_id: Uuid,
        label: &str,
        key_id: &str,
        secret_ciphertext: &[u8],
        can_read: bool,
        can_trade: bool,
        ip_allowlist: &[String],
        key_hash: Option<&[u8]>,
        prefix: Option<&str>,
    ) -> Result<ApiKeyRecord> {
        let row = sqlx::query_as::<_, ApiKeyRecord>(&format!(
            r#"
            INSERT INTO api_keys (
                id, account_id, venue_id, label, key_id, secret_ciphertext,
                can_read, can_trade, ip_allowlist, key_hash, prefix
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text[]::cidr[], $10, $11)
            RETURNING {KEY_RETURNING}
            "#
        ))
        .bind(id)
        .bind(account_id)
        .bind(venue::id())
        .bind(label)
        .bind(key_id)
        .bind(secret_ciphertext)
        .bind(can_read)
        .bind(can_trade)
        .bind(ip_allowlist)
        .bind(key_hash)
        .bind(prefix)
        .fetch_one(&self.postgres)
        .await?;
        Ok(row)
    }

    pub async fn list_api_keys(&self, account_id: Uuid) -> Result<Vec<ApiKeyPublicRow>> {
        let rows = sqlx::query_as::<_, ApiKeyPublicRow>(
            r#"
            SELECT id, account_id, label, key_id, can_read, can_trade,
                   ip_allowlist::text[] AS ip_allowlist,
                   created_at, revoked_at, last_used_at
            FROM api_keys
            WHERE account_id = $1 AND venue_id = $2
            ORDER BY created_at, id
            "#,
        )
        .bind(account_id)
        .bind(venue::id())
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    /// Sets `revoked_at` if it is still null. A second call keeps the original time.
    pub async fn revoke_api_key(
        &self,
        id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>> {
        let revoked: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT api_key_revoke($1, $2, $3)")
                .bind(id)
                .bind(account_id)
                .bind(venue::id())
                .fetch_one(&self.postgres)
                .await?;
        Ok(revoked)
    }

    pub async fn find_api_key_by_hash(&self, key_hash: &[u8]) -> Result<Option<ApiKeyRecord>> {
        let row = sqlx::query_as::<_, ApiKeyRecord>(&format!(
            "SELECT {KEY_RETURNING} FROM api_keys WHERE key_hash = $1 AND venue_id = $2"
        ))
        .bind(key_hash)
        .bind(venue::id())
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row)
    }

    pub async fn set_api_key_withdraw(&self, id: Uuid, account_id: Uuid) -> Result<()> {
        sqlx::query("SELECT api_key_set_withdraw($1, $2, $3)")
            .bind(id)
            .bind(account_id)
            .bind(venue::id())
            .execute(&self.postgres)
            .await
            .map_err(crate::errors::ExchangeError::from_raised)?;
        Ok(())
    }

    pub async fn find_api_key(&self, key_id: &str) -> Result<Option<ApiKeyRecord>> {
        let row = sqlx::query_as::<_, ApiKeyRecord>(&format!(
            "SELECT {KEY_RETURNING} FROM api_keys WHERE key_id = $1 AND venue_id = $2"
        ))
        .bind(key_id)
        .bind(venue::id())
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row)
    }

    pub async fn record_api_key_use(
        &self,
        id: Uuid,
        key_id: &str,
        account_id: Uuid,
        ip: Option<&str>,
        route: &str,
        result: &str,
        touch: bool,
    ) -> Result<()> {
        let mut tx = self.postgres.begin().await?;
        sqlx::query(
            r#"
            INSERT INTO api_key_events (key_id, account_id, ip, route, result)
            VALUES ($1, $2, $3::inet, $4, $5)
            "#,
        )
        .bind(key_id)
        .bind(account_id)
        .bind(ip)
        .bind(route)
        .bind(result)
        .execute(&mut *tx)
        .await?;
        if touch {
            sqlx::query("SELECT api_key_touch($1)")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Effective read and trade budgets for this account. Missing venue row is `RISK_CAP_MISSING`.
    pub async fn api_key_rate_caps(&self, account_id: Uuid) -> Result<(i32, i32)> {
        let caps = self.effective_risk_caps(account_id).await?;
        Ok((caps.api_read_per_10s, caps.api_trade_per_10s))
    }
}
