use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::Result;

pub fn ua_hash(user_agent: &[u8]) -> [u8; 32] {
    Sha256::digest(user_agent).into()
}

impl Db {
    /// One device per `(account_id, SHA-256 of the User-Agent bytes)`. An empty User-Agent is still a device.
    /// A repeat sighting moves `last_ip` and `last_seen_at`; a missing IP keeps the previous `last_ip`.
    pub async fn upsert_device(
        &self,
        account_id: Uuid,
        user_agent: &[u8],
        ip: Option<&str>,
    ) -> Result<Uuid> {
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO devices (account_id, user_agent, ua_hash, first_ip, last_ip)
            VALUES ($1, $2, $3, $4, $4)
            ON CONFLICT (account_id, ua_hash) DO UPDATE
            SET last_ip = COALESCE(EXCLUDED.last_ip, devices.last_ip),
                last_seen_at = CURRENT_TIMESTAMP
            RETURNING id
            "#,
        )
        .bind(account_id)
        .bind(String::from_utf8_lossy(user_agent).into_owned())
        .bind(ua_hash(user_agent).to_vec())
        .bind(ip)
        .fetch_one(&self.postgres)
        .await?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_user_agent_hashes_to_sha256_of_nothing() {
        assert_eq!(
            hex::encode(ua_hash(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
