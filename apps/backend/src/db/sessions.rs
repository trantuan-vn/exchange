use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::domain::Account;

impl Db {
    pub async fn create_session(
        &self,
        account_id: Uuid,
        token_hash: &[u8],
        expires_at: DateTime<Utc>,
        ip: Option<&str>,
        user_agent: Option<&str>,
    ) -> Result<Uuid> {
        let id = Uuid::new_v4();
        sqlx::query(
            r#"
            INSERT INTO sessions (id, account_id, venue_id, token_hash, expires_at, ip, user_agent)
            SELECT $1, a.id, a.venue_id, $2, $3, $4, $5
            FROM accounts a
            WHERE a.id = $6
            "#,
        )
        .bind(id)
        .bind(token_hash)
        .bind(expires_at)
        .bind(ip)
        .bind(user_agent)
        .bind(account_id)
        .execute(&self.postgres)
        .await?;
        Ok(id)
    }

    pub async fn account_for_session_token(&self, token_hash: &[u8]) -> Result<Option<Account>> {
        let session_venue: Option<String> = sqlx::query_scalar(
            "SELECT venue_id FROM sessions WHERE token_hash = $1 AND expires_at > NOW()",
        )
        .bind(token_hash)
        .fetch_optional(&self.postgres)
        .await?;
        let Some(session_venue) = session_venue else {
            return Ok(None);
        };
        if session_venue != crate::venue::id() {
            crate::metrics::inc_venue_mismatch();
            return Err(ExchangeError::VenueMismatch);
        }
        let row = sqlx::query_as::<_, crate::models::db::AccountRow>(
            r#"
            SELECT a.id, a.venue_id, a.signing_address, a.created_at,
                   a.status::TEXT AS status, a.party_id, a.investor_class::TEXT AS investor_class,
                   a.close_only, a.kind::TEXT AS kind
            FROM sessions s
            JOIN accounts a ON a.id = s.account_id
            WHERE s.token_hash = $1 AND s.expires_at > NOW()
            "#,
        )
        .bind(token_hash)
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row.map(Into::into))
    }

    pub async fn revoke_session(&self, token_hash: &[u8]) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(token_hash)
            .execute(&self.postgres)
            .await?;
        Ok(())
    }

    /// Reserve a nonce. An expired row for the same nonce is removed first.
    pub async fn claim_nonce(
        &self,
        nonce: &str,
        account_id: Uuid,
        expires_at: DateTime<Utc>,
    ) -> Result<()> {
        sqlx::query("DELETE FROM auth_nonces WHERE nonce = $1 AND expires_at <= NOW()")
            .bind(nonce)
            .execute(&self.postgres)
            .await?;
        let inserted = sqlx::query(
            r#"
            INSERT INTO auth_nonces (nonce, account_id, expires_at)
            VALUES ($1, $2, $3)
            ON CONFLICT (nonce) DO NOTHING
            "#,
        )
        .bind(nonce)
        .bind(account_id)
        .bind(expires_at)
        .execute(&self.postgres)
        .await?;
        if inserted.rows_affected() == 0 {
            return Err(ExchangeError::BadSignature);
        }
        Ok(())
    }
}
