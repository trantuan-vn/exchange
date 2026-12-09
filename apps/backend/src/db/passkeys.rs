use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::Result;

pub struct StoredPasskey {
    pub account_id: Uuid,
    pub public_key: Vec<u8>,
    pub sign_count: i64,
}

impl Db {
    pub async fn insert_passkey_challenge(
        &self,
        challenge_hash: &[u8],
        kind: &str,
        user_handle: Option<&[u8]>,
        expires_at: DateTime<Utc>,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO passkey_challenges (challenge_hash, kind, user_handle, expires_at)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(challenge_hash)
        .bind(kind)
        .bind(user_handle)
        .bind(expires_at)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    /// Delete a live challenge. `None` means it was missing, expired, or already used.
    pub async fn consume_passkey_challenge(
        &self,
        challenge_hash: &[u8],
        kind: &str,
    ) -> Result<Option<Option<Vec<u8>>>> {
        let row = sqlx::query_as::<_, (Option<Vec<u8>>,)>(
            r#"
            DELETE FROM passkey_challenges
            WHERE challenge_hash = $1 AND kind = $2 AND expires_at > NOW()
            RETURNING user_handle
            "#,
        )
        .bind(challenge_hash)
        .bind(kind)
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row.map(|row| row.0))
    }

    pub async fn insert_passkey(
        &self,
        credential_id: &[u8],
        account_id: Uuid,
        public_key: &[u8],
        sign_count: i64,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO passkey_credentials (credential_id, account_id, public_key, sign_count)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(credential_id)
        .bind(account_id)
        .bind(public_key)
        .bind(sign_count)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn passkey_by_id(&self, credential_id: &[u8]) -> Result<Option<StoredPasskey>> {
        let row = sqlx::query_as::<_, (Uuid, Vec<u8>, i64)>(
            r#"
            SELECT account_id, public_key, sign_count
            FROM passkey_credentials
            WHERE credential_id = $1
            "#,
        )
        .bind(credential_id)
        .fetch_optional(&self.postgres)
        .await?;
        Ok(
            row.map(|(account_id, public_key, sign_count)| StoredPasskey {
                account_id,
                public_key,
                sign_count,
            }),
        )
    }

    /// Move the counter forward only when it is still the value we verified against.
    pub async fn advance_passkey_counter(
        &self,
        credential_id: &[u8],
        expected: i64,
        next: i64,
    ) -> Result<bool> {
        let result = sqlx::query(
            r#"
            UPDATE passkey_credentials
            SET sign_count = $3
            WHERE credential_id = $1 AND sign_count = $2 AND $3 > sign_count
            "#,
        )
        .bind(credential_id)
        .bind(expected)
        .bind(next)
        .execute(&self.postgres)
        .await?;
        Ok(result.rows_affected() == 1)
    }
}
