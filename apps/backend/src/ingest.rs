//! ClickHouse consumer. It is not on the match loop. A failed insert does not
//! change trades, orders, or the ledger on the primary.

use std::time::Duration;

use crate::db::Db;

const LOCK_CLASS: i32 = 4815;
const LOCK_KEY: i32 = 162_342;

pub async fn run(db: Db) -> anyhow::Result<()> {
    let mut lock = db
        .postgres
        .acquire()
        .await
        .map_err(|error| anyhow::anyhow!("ingest lock: {error}"))?;
    let held: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1, $2)")
        .bind(LOCK_CLASS)
        .bind(LOCK_KEY)
        .fetch_one(&mut *lock)
        .await
        .map_err(|error| anyhow::anyhow!("ingest lock: {error}"))?;
    if !held {
        drop(lock);
        std::future::pending::<()>().await;
        return Ok(());
    }
    loop {
        if let Err(error) = pull_once(&db).await {
            log::warn!("clickhouse ingest: {error}");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Copy committed trades into ClickHouse. Stops at the first insert error and
/// leaves that trade, and the cursor, unchanged.
pub async fn pull_once(db: &Db) -> Result<u64, String> {
    let trades = db
        .trades_pending_ingest(200)
        .await
        .map_err(|error| error.to_string())?;
    let mut copied = 0u64;
    for trade in trades {
        db.insert_trade_to_clickhouse(&trade)
            .await
            .map_err(|error| error.to_string())?;
        db.advance_ingest_cursor(trade.timestamp, trade.id)
            .await
            .map_err(|error| error.to_string())?;
        copied += 1;
    }
    Ok(copied)
}
