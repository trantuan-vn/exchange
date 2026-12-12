//! Gates that run before a sealed book listens. `internal` skips them.

use std::path::Path;

use crate::db::Db;
use crate::venue;

/// A second `DATABASE_URL*` variable means this process was handed another book.
pub fn reject_extra_database() -> Result<(), String> {
    if venue::is_internal() {
        return Ok(());
    }
    for (key, _) in std::env::vars() {
        if key.starts_with("DATABASE_URL") && key != "DATABASE_URL" {
            return Err("EXTRA_DATABASE".into());
        }
    }
    Ok(())
}

/// A licensed book needs exactly one sealed `venues` row, and it must be this process.
pub async fn reject_unsealed(db: &Db) -> Result<(), String> {
    if venue::is_internal() {
        return Ok(());
    }
    let id = venue::id();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM venues")
        .fetch_one(&db.postgres)
        .await
        .map_err(|error| error.to_string())?;
    let sealed = sqlx::query_scalar::<_, Option<chrono::DateTime<chrono::Utc>>>(
        "SELECT sealed_at FROM venues WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&db.postgres)
    .await
    .map_err(|error| error.to_string())?
    .flatten();
    if count != 1 || sealed.is_none() {
        return Err("VENUE_UNSEALED".into());
    }
    Ok(())
}

/// Region, backup, ClickHouse name, and the KYC directory must match the sealed row.
pub async fn reject_residency(db: &Db) -> Result<(), String> {
    if venue::is_internal() {
        return Ok(());
    }
    let id = venue::id();
    let region: Option<String> = sqlx::query_scalar("SELECT data_region FROM venues WHERE id = $1")
        .bind(id)
        .fetch_optional(&db.postgres)
        .await
        .map_err(|error| error.to_string())?;
    let region = region.unwrap_or_default();
    let data = std::env::var("DATA_REGION").unwrap_or_default();
    let backup = std::env::var("BACKUP_REGION").unwrap_or_default();
    if region.is_empty() || data != region || backup != region {
        return Err("REGION_MISMATCH".into());
    }
    let clickhouse = std::env::var("CLICKHOUSE_DATABASE").unwrap_or_default();
    if clickhouse != format!("exchange_{id}") {
        return Err("CH_VENUE".into());
    }
    let store = std::env::var("KYC_STORE").unwrap_or_default();
    if store.trim().is_empty() {
        return Err("STORE_VENUE".into());
    }
    let dir = Path::new(store.trim());
    let marker = dir.join(".venue");
    if marker.is_file() {
        let found = std::fs::read_to_string(&marker).map_err(|_| "STORE_VENUE".to_string())?;
        if found.trim() != id {
            return Err("STORE_VENUE".into());
        }
        return Ok(());
    }
    let empty = std::fs::read_dir(dir)
        .map_err(|_| "STORE_VENUE".to_string())?
        .next()
        .is_none();
    if !empty {
        return Err("STORE_VENUE".into());
    }
    std::fs::write(&marker, id).map_err(|_| "STORE_VENUE".to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&marker, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}
