//! Gates that run before a sealed book listens. `internal` skips them.

use std::net::SocketAddr;
use std::path::Path;

use crate::db::Db;
use crate::venue;

/// `SCALE_OVERLAY=prod` is set only by the prod kustomize overlay.
pub fn prod_overlay_from_env() -> bool {
    matches!(std::env::var("SCALE_OVERLAY").ok().as_deref(), Some("prod"))
}

/// Lab and local sealed books keep a loopback ops listener.
/// The prod overlay replaces that rule: the ops port and the customer `PORT`
/// are different, and the ops address is not loopback so Service `ops` can reach it.
pub fn reject_ops_bind(
    ops_addr: &str,
    customer_port: u16,
    prod_overlay: bool,
) -> Result<(), String> {
    let socket: SocketAddr = ops_addr
        .parse()
        .map_err(|_| "OPS_ADDR is not a socket address".to_string())?;
    if prod_overlay {
        if socket.ip().is_loopback() || socket.port() == customer_port {
            return Err(
                "prod overlay requires OPS_ADDR on a non-loopback address and a different port from PORT"
                    .into(),
            );
        }
        return Ok(());
    }
    if !socket.ip().is_loopback() {
        return Err("a sealed book requires a loopback OPS_ADDR".into());
    }
    Ok(())
}

/// The process that still commits the book must not use the transaction pool.
pub fn reject_pool_for_book(pg_host: &str, prod_overlay: bool) -> Result<(), String> {
    if prod_overlay && pg_host.to_ascii_lowercase().contains("pool") {
        return Err("POOL_FORBIDDEN".into());
    }
    Ok(())
}

/// Object storage, when configured, stays in the sealed region. `None` is the disk store.
pub fn reject_object_region(
    sealed_region: &str,
    object_region: Option<&str>,
) -> Result<(), String> {
    match object_region {
        None => Ok(()),
        Some(region) if !sealed_region.is_empty() && region == sealed_region => Ok(()),
        Some(_) => Err("REGION_MISMATCH".into()),
    }
}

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
    if crate::kyc::object::ObjectStore::configured() {
        let configured = std::env::var("KYC_OBJECT_REGION").unwrap_or_default();
        return reject_object_region(&region, Some(configured.trim()));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_ops_stays_on_loopback() {
        assert!(reject_ops_bind("127.0.0.1:8002", 8888, false).is_ok());
        assert!(reject_ops_bind("0.0.0.0:8002", 8888, false)
            .unwrap_err()
            .contains("loopback"));
    }

    #[test]
    fn prod_ops_is_a_different_reachable_port() {
        assert!(reject_ops_bind("0.0.0.0:8002", 8888, true).is_ok());
        assert!(reject_ops_bind("10.0.0.8:8002", 8888, true).is_ok());
        assert!(reject_ops_bind("0.0.0.0:8888", 8888, true).is_err());
        assert!(reject_ops_bind("127.0.0.1:8002", 8888, true).is_err());
        assert_eq!(
            reject_pool_for_book("postgres-pool", true).unwrap_err(),
            "POOL_FORBIDDEN"
        );
        assert!(reject_pool_for_book("postgres-rw", true).is_ok());
        assert!(reject_pool_for_book("postgres-pool", false).is_ok());
    }

    #[test]
    fn object_storage_stays_in_the_sealed_region() {
        assert!(reject_object_region("vn", None).is_ok());
        assert!(reject_object_region("vn", Some("vn")).is_ok());
        assert_eq!(
            reject_object_region("vn", Some("us-east-1")).unwrap_err(),
            "REGION_MISMATCH"
        );
        assert_eq!(
            reject_object_region("vn", Some("")).unwrap_err(),
            "REGION_MISMATCH"
        );
    }
}
