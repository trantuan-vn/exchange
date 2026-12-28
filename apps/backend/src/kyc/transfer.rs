//! One-way identity package. No balances, sessions, or API keys.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::Row;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::kyc::crypto::{self, PiiKeys};
use crate::models::domain::Account;
use crate::venue;

/// Books a customer may send an identity package to. The current book is omitted.
/// Only ids listed in `EXPORT_DESTINATION_VENUES` are offered. An unset or empty
/// value means no destination book is available on this deployment.
pub fn export_destinations() -> Vec<String> {
    let current = venue::id();
    let raw = std::env::var("EXPORT_DESTINATION_VENUES").unwrap_or_default();
    let mut destinations = Vec::new();
    for part in raw.split(',') {
        let id = part.trim().to_ascii_lowercase();
        if id.len() < 2 || id == current || destinations.iter().any(|seen| seen == &id) {
            continue;
        }
        destinations.push(id);
    }
    destinations
}

pub fn is_export_destination(destination_venue: &str) -> bool {
    export_destinations()
        .iter()
        .any(|id| id == destination_venue)
}

pub async fn consent(
    db: &Db,
    account: &Account,
    destination_venue: &str,
    statement_sha256: &str,
) -> Result<Uuid> {
    if destination_venue == venue::id()
        || destination_venue.len() < 2
        || !is_export_destination(destination_venue)
    {
        return Err(ExchangeError::InvalidParameter {
            message: "destination".into(),
        });
    }
    let hash = hex::decode(statement_sha256).map_err(|_| ExchangeError::InvalidParameter {
        message: "statement_sha256".into(),
    })?;
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM data_transfer_consents
         WHERE venue_id = $1 AND account_id = $2 AND destination_venue = $3 AND revoked_at IS NULL
         ORDER BY created_at LIMIT 1",
    )
    .bind(venue::id())
    .bind(account.id)
    .bind(destination_venue)
    .fetch_optional(&db.postgres)
    .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO data_transfer_consents (venue_id, account_id, destination_venue, statement_sha256)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(venue::id())
    .bind(account.id)
    .bind(destination_venue)
    .bind(&hash)
    .fetch_one(&db.postgres)
    .await?;
    Ok(id)
}

pub async fn export_package(
    db: &Db,
    keys: &PiiKeys,
    account: &Account,
    consent_id: Uuid,
    transit_key_hex: &str,
) -> Result<Value> {
    let transit = parse_key(transit_key_hex)?;
    let consent = sqlx::query(
        "SELECT destination_venue, statement_sha256, revoked_at
         FROM data_transfer_consents
         WHERE id = $1 AND account_id = $2 AND venue_id = $3",
    )
    .bind(consent_id)
    .bind(account.id)
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::ConsentRequired)?;
    let revoked: Option<chrono::DateTime<chrono::Utc>> = consent.get("revoked_at");
    if revoked.is_some() {
        return Err(ExchangeError::ConsentRequired);
    }
    let party =
        sqlx::query("SELECT id, kind::text AS kind, id_hmac FROM parties WHERE account_id = $1")
            .bind(account.id)
            .fetch_optional(&db.postgres)
            .await?
            .ok_or(ExchangeError::KycIncomplete)?;
    let party_id: Uuid = party.get("id");
    let attributes = sqlx::query(
        "SELECT field, ciphertext FROM party_attributes WHERE party_id = $1 ORDER BY id",
    )
    .bind(party_id)
    .fetch_all(&db.postgres)
    .await?;
    let documents = sqlx::query(
        "SELECT kind, plaintext_sha256, sealed_sha256 FROM kyc_documents WHERE account_id = $1",
    )
    .bind(account.id)
    .fetch_all(&db.postgres)
    .await?;
    let statement: Vec<u8> = consent.get("statement_sha256");
    let package = json!({
        "source_venue": venue::id(),
        "export_id": Uuid::new_v4(),
        "destination_venue": consent.get::<String, _>("destination_venue"),
        "party_kind": party.get::<String, _>("kind"),
        "id_hmac": hex::encode(party.get::<Vec<u8>, _>("id_hmac")),
        "attributes": attributes.iter().map(|row| json!({
            "field": row.get::<String, _>("field"),
            "ciphertext": hex::encode(row.get::<Vec<u8>, _>("ciphertext")),
        })).collect::<Vec<_>>(),
        "documents": documents.iter().map(|row| json!({
            "kind": row.get::<String, _>("kind"),
            "plaintext_sha256": hex::encode(row.get::<Vec<u8>, _>("plaintext_sha256")),
            "sealed_sha256": hex::encode(row.get::<Vec<u8>, _>("sealed_sha256")),
        })).collect::<Vec<_>>(),
        "statement_sha256": hex::encode(statement),
    });
    let plaintext =
        serde_json::to_vec(&package).map_err(|error| ExchangeError::Internal(error.to_string()))?;
    let sealed = crypto::PiiKeys::seal_with_key(&transit, &plaintext)?;
    let package_hash = Sha256::digest(&sealed);
    let _ = keys;
    sqlx::query(
        "INSERT INTO kyc_exports (consent_id, venue_id, account_id, package_sha256)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(consent_id)
    .bind(venue::id())
    .bind(account.id)
    .bind(package_hash.as_slice())
    .execute(&db.postgres)
    .await?;
    Ok(json!({ "package": hex::encode(sealed) }))
}

pub async fn import_package(
    db: &Db,
    keys: &PiiKeys,
    account: &Account,
    package_hex: &str,
    transit_key_hex: &str,
) -> Result<Uuid> {
    if account.status != crate::models::domain::AccountStatus::Draft {
        return Err(ExchangeError::InvalidParameter {
            message: "draft".into(),
        });
    }
    let transit = parse_key(transit_key_hex)?;
    let bytes = hex::decode(package_hex).map_err(|_| ExchangeError::InvalidParameter {
        message: "package".into(),
    })?;
    let opened = crypto::PiiKeys::open_with_key(&transit, &bytes)?;
    let package: Value =
        serde_json::from_slice(&opened).map_err(|_| ExchangeError::InvalidParameter {
            message: "package".into(),
        })?;
    if package.get("ledger").is_some()
        || package.get("api_keys").is_some()
        || package.get("sessions").is_some()
        || package.get("balances").is_some()
    {
        return Err(ExchangeError::PackageIdentity);
    }
    let destination = package
        .get("destination_venue")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if destination != venue::id() {
        return Err(ExchangeError::PackageIdentity);
    }
    let id_hmac = hex::decode(
        package
            .get("id_hmac")
            .and_then(|value| value.as_str())
            .unwrap_or(""),
    )
    .map_err(|_| ExchangeError::PackageIdentity)?;
    let existing: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT id_hmac FROM parties WHERE account_id = $1")
            .bind(account.id)
            .fetch_optional(&db.postgres)
            .await?;
    if let Some(have) = existing.as_ref() {
        if have != &id_hmac {
            return Err(ExchangeError::PackageIdentity);
        }
    }
    let kind = package
        .get("party_kind")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let source_venue = package
        .get("source_venue")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let export_id = package
        .get("export_id")
        .and_then(|value| value.as_str())
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or(ExchangeError::InvalidParameter {
            message: "export_id".into(),
        })?;
    let mut tx = db.postgres.begin().await?;
    let party_id: Uuid = if existing.is_some() {
        sqlx::query_scalar("SELECT id FROM parties WHERE account_id = $1")
            .bind(account.id)
            .fetch_one(&mut *tx)
            .await?
    } else {
        sqlx::query_scalar(
            "INSERT INTO parties (venue_id, account_id, kind, id_hmac)
             VALUES ($1, $2, $3::party_kind, $4) RETURNING id",
        )
        .bind(venue::id())
        .bind(account.id)
        .bind(kind)
        .bind(&id_hmac)
        .fetch_one(&mut *tx)
        .await
        .map_err(ExchangeError::from_raised)?
    };
    sqlx::query("UPDATE accounts SET party_id = $2 WHERE id = $1 AND party_id IS NULL")
        .bind(account.id)
        .bind(party_id)
        .execute(&mut *tx)
        .await?;
    let application_id: Uuid = sqlx::query_scalar(
        "INSERT INTO kyc_applications (account_id, party_id) VALUES ($1, $2) RETURNING id",
    )
    .bind(account.id)
    .bind(party_id)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(rows) = package.get("attributes").and_then(|value| value.as_array()) {
        for row in rows {
            let field = row
                .get("field")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let ciphertext = hex::decode(
                row.get("ciphertext")
                    .and_then(|value| value.as_str())
                    .unwrap_or(""),
            )
            .unwrap_or_default();
            if field.is_empty() || ciphertext.is_empty() {
                continue;
            }
            sqlx::query(
                "INSERT INTO party_attributes (party_id, application_id, field, ciphertext)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(party_id)
            .bind(application_id)
            .bind(field)
            .bind(&ciphertext)
            .execute(&mut *tx)
            .await?;
        }
    }
    if let Some(rows) = package.get("documents").and_then(|value| value.as_array()) {
        for row in rows {
            let kind = row
                .get("kind")
                .and_then(|value| value.as_str())
                .unwrap_or("passport");
            let plain = hex::decode(
                row.get("plaintext_sha256")
                    .and_then(|value| value.as_str())
                    .unwrap_or(""),
            )
            .unwrap_or_else(|_| vec![0; 32]);
            let sealed = hex::decode(
                row.get("sealed_sha256")
                    .and_then(|value| value.as_str())
                    .unwrap_or(""),
            )
            .unwrap_or_else(|_| vec![0; 32]);
            sqlx::query(
                "INSERT INTO kyc_documents (
                    account_id, application_id, kind, content_type, plaintext_sha256, sealed_sha256, byte_length
                 ) VALUES ($1, $2, $3, 'application/octet-stream', $4, $5, 1)",
            )
            .bind(account.id)
            .bind(application_id)
            .bind(kind)
            .bind(&plain)
            .bind(&sealed)
            .execute(&mut *tx)
            .await?;
        }
    }
    let import_id: Uuid = sqlx::query_scalar(
        "INSERT INTO kyc_imports (venue_id, account_id, source_venue, source_export_id, package_sha256)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(venue::id())
    .bind(account.id)
    .bind(&source_venue)
    .bind(export_id)
    .bind(Sha256::digest(&bytes).as_slice())
    .fetch_one(&mut *tx)
    .await
    .map_err(ExchangeError::from_raised)?;
    tx.commit().await?;
    let _ = keys;
    Ok(import_id)
}

fn parse_key(hex_key: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(hex_key.trim()).map_err(|_| ExchangeError::InvalidParameter {
        message: "transit_key".into(),
    })?;
    if bytes.len() != 32 {
        return Err(ExchangeError::InvalidParameter {
            message: "transit_key".into(),
        });
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(key)
}

#[cfg(test)]
mod tests {
    #[test]
    fn destinations_omit_the_current_book() {
        let current = crate::venue::id();
        let destinations = super::export_destinations();
        assert!(!destinations.iter().any(|id| id == current));
        assert!(destinations.iter().all(|id| id.len() >= 2));
        if std::env::var("EXPORT_DESTINATION_VENUES")
            .unwrap_or_default()
            .trim()
            .is_empty()
        {
            assert!(destinations.is_empty());
        }
    }
}
