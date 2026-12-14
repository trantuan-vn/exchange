//! One holder per book. The epoch on `sequencer_fence` is the write right.
//! The matching transaction locks that row until it commits. A dedicated
//! connection, not the transaction pool, renews the lease.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use sqlx::postgres::PgPool;
use sqlx::{Connection, PgConnection, Row};
use tokio::sync::Mutex;

use crate::errors::ExchangeError;
use crate::metrics;
use crate::venue;

const LOCK_KEY: i64 = 0x4558_4348_464e_4301;

pub struct Fence {
    epoch: i64,
    holder: String,
    venue: String,
    stop: Arc<AtomicBool>,
    conn: Arc<Mutex<Option<PgConnection>>>,
    epoch_slot: Arc<std::sync::atomic::AtomicI64>,
}

pub fn holder_name() -> String {
    std::env::var("POD_NAME").unwrap_or_else(|_| format!("local-{}", std::process::id()))
}

pub async fn try_acquire(
    pool: &PgPool,
    holder: &str,
    epoch_slot: Arc<std::sync::atomic::AtomicI64>,
    lost: Arc<tokio::sync::Notify>,
) -> Result<Option<Fence>, ExchangeError> {
    let venue = venue::id().to_string();
    let mut conn = dedicated(pool).await?;
    sqlx::query(
        "INSERT INTO sequencer_fence (venue_id, market_group, epoch)
         VALUES ($1, 'all', 0)
         ON CONFLICT DO NOTHING",
    )
    .bind(&venue)
    .execute(&mut conn)
    .await?;

    let won = cas_expired(&mut conn, holder, &venue).await?;
    let epoch = if let Some(epoch) = won {
        let _ = try_lock(&mut conn).await?;
        Some(epoch)
    } else if let Some(epoch) = adopt(&mut conn, holder, &venue).await? {
        Some(epoch)
    } else if try_lock(&mut conn).await? {
        match crash_takeover(&mut conn, holder, &venue).await? {
            Some(epoch) => Some(epoch),
            None => {
                let _ = unlock(&mut conn).await;
                None
            }
        }
    } else {
        None
    };

    let Some(epoch) = epoch else {
        return Ok(None);
    };
    epoch_slot.store(epoch, Ordering::SeqCst);
    metrics::set_fence_epoch(epoch);
    let stop = Arc::new(AtomicBool::new(false));
    let conn = Arc::new(Mutex::new(Some(conn)));
    spawn_renew(
        Arc::clone(&conn),
        Arc::clone(&stop),
        Arc::clone(&lost),
        Arc::clone(&epoch_slot),
        venue.clone(),
        holder.to_string(),
        epoch,
    );
    Ok(Some(Fence {
        epoch,
        holder: holder.to_string(),
        venue,
        stop,
        conn,
        epoch_slot,
    }))
}

impl Fence {
    pub fn epoch(&self) -> i64 {
        self.epoch
    }

    pub async fn release(self) {
        self.stop.store(true, Ordering::SeqCst);
        let mut guard = self.conn.lock().await;
        if let Some(conn) = guard.as_mut() {
            let _ = sqlx::query(
                "UPDATE sequencer_fence
                 SET leased_until = now() - interval '1 second'
                 WHERE venue_id = $1 AND market_group = 'all' AND epoch = $2 AND holder = $3",
            )
            .bind(&self.venue)
            .bind(self.epoch)
            .bind(&self.holder)
            .execute(&mut *conn)
            .await;
            let _ = unlock(conn).await;
        }
        *guard = None;
        if self.epoch_slot.load(Ordering::SeqCst) == self.epoch {
            self.epoch_slot.store(0, Ordering::SeqCst);
            metrics::set_fence_epoch(0);
        }
    }
}

pub async fn promote(pool: &PgPool, holder: &str, seen: i64) -> Result<Option<i64>, ExchangeError> {
    let mut conn = dedicated(pool).await?;
    let epoch: Option<i64> = sqlx::query_scalar(
        "UPDATE sequencer_fence
         SET epoch = epoch + 1,
             holder = $1,
             leased_until = now() + interval '10 seconds'
         WHERE venue_id = $2
           AND market_group = 'all'
           AND epoch = $3
         RETURNING epoch",
    )
    .bind(holder)
    .bind(venue::id())
    .bind(seen)
    .fetch_optional(&mut conn)
    .await?;
    Ok(epoch)
}

/// Lock the fence row until this transaction ends. The stored epoch must still
/// be the one this process holds. A mismatch rolls the caller back.
pub async fn lock_epoch(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    held: i64,
) -> Result<i64, ExchangeError> {
    if held <= 0 {
        return Err(ExchangeError::Internal("fence epoch lost".into()));
    }
    let row = sqlx::query(
        "SELECT epoch FROM sequencer_fence
         WHERE venue_id = $1 AND market_group = 'all'
         FOR UPDATE",
    )
    .bind(venue::id())
    .fetch_optional(&mut **tx)
    .await?;
    let Some(row) = row else {
        return Err(ExchangeError::Internal("fence epoch lost".into()));
    };
    let epoch: i64 = row.get("epoch");
    if epoch != held {
        return Err(ExchangeError::Internal("fence epoch lost".into()));
    }
    Ok(epoch)
}

async fn cas_expired(
    conn: &mut PgConnection,
    holder: &str,
    venue: &str,
) -> Result<Option<i64>, ExchangeError> {
    let seen: i64 = sqlx::query_scalar(
        "SELECT epoch FROM sequencer_fence WHERE venue_id = $1 AND market_group = 'all'",
    )
    .bind(venue)
    .fetch_one(&mut *conn)
    .await?;
    let epoch: Option<i64> = sqlx::query_scalar(
        "UPDATE sequencer_fence
         SET epoch = epoch + 1,
             holder = $1,
             leased_until = now() + interval '10 seconds'
         WHERE venue_id = $2
           AND market_group = 'all'
           AND epoch = $3
           AND (leased_until IS NULL OR leased_until < now())
         RETURNING epoch",
    )
    .bind(holder)
    .bind(venue)
    .bind(seen)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(epoch)
}

async fn adopt(
    conn: &mut PgConnection,
    holder: &str,
    venue: &str,
) -> Result<Option<i64>, ExchangeError> {
    let row = sqlx::query(
        "SELECT epoch FROM sequencer_fence
         WHERE venue_id = $1 AND market_group = 'all'
           AND holder = $2 AND epoch > 0 AND leased_until >= now()",
    )
    .bind(venue)
    .bind(holder)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(|row| row.get("epoch")))
}

async fn crash_takeover(
    conn: &mut PgConnection,
    holder: &str,
    venue: &str,
) -> Result<Option<i64>, ExchangeError> {
    let epoch: Option<i64> = sqlx::query_scalar(
        "UPDATE sequencer_fence
         SET epoch = epoch + 1,
             holder = $1,
             leased_until = now() + interval '10 seconds'
         WHERE venue_id = $2
           AND market_group = 'all'
           AND holder IS DISTINCT FROM $1
           AND leased_until IS NOT NULL
           AND leased_until >= now()
         RETURNING epoch",
    )
    .bind(holder)
    .bind(venue)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(epoch)
}

async fn try_lock(conn: &mut PgConnection) -> Result<bool, ExchangeError> {
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(LOCK_KEY)
        .fetch_one(&mut *conn)
        .await?;
    Ok(locked)
}

async fn unlock(conn: &mut PgConnection) -> Result<(), ExchangeError> {
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(LOCK_KEY)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn dedicated(pool: &PgPool) -> Result<PgConnection, ExchangeError> {
    let options = pool.connect_options().clone();
    Ok(PgConnection::connect_with(&options).await?)
}

fn spawn_renew(
    conn: Arc<Mutex<Option<PgConnection>>>,
    stop: Arc<AtomicBool>,
    lost: Arc<tokio::sync::Notify>,
    epoch_slot: Arc<std::sync::atomic::AtomicI64>,
    venue: String,
    holder: String,
    epoch: i64,
) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let mut guard = conn.lock().await;
            let Some(conn) = guard.as_mut() else {
                return;
            };
            let renewed: Result<Option<i64>, sqlx::Error> = sqlx::query_scalar(
                "UPDATE sequencer_fence
                 SET leased_until = now() + interval '10 seconds'
                 WHERE venue_id = $1 AND market_group = 'all' AND epoch = $2 AND holder = $3
                 RETURNING epoch",
            )
            .bind(&venue)
            .bind(epoch)
            .bind(&holder)
            .fetch_optional(&mut *conn)
            .await;
            drop(guard);
            if stop.load(Ordering::SeqCst) {
                return;
            }
            match renewed {
                Ok(Some(_)) => {}
                _ => {
                    if epoch_slot.load(Ordering::SeqCst) == epoch {
                        epoch_slot.store(0, Ordering::SeqCst);
                        metrics::set_fence_epoch(0);
                    }
                    lost.notify_waiters();
                    return;
                }
            }
        }
    });
}
