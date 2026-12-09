//! Sim chain (feature `test-tools`). Tests and the admin sim routes write what each block source
//! reports through these functions; `custodyd` then reads the same tables as for a real adapter.
//! Hashes are SHA-256 of the body. Nothing here touches the ledger.

use sqlx::Row;
use uuid::Uuid;

use super::chain::{self, ChainBroadcast, ChainSource};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};

async fn ensure_mempool(db: &Db) -> Result<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS sim_mempool (
            tx_hash TEXT PRIMARY KEY,
            token_ticker TEXT NOT NULL,
            body BYTEA NOT NULL,
            mined BOOLEAN NOT NULL DEFAULT FALSE,
            dropped BOOLEAN NOT NULL DEFAULT FALSE,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
        )
        "#,
    )
    .execute(&db.postgres)
    .await?;
    Ok(())
}

/// The sim network. Broadcast puts a body in the mempool; [`sim_mine`] puts it in a block.
pub struct SimChain;

impl ChainSource for SimChain {
    async fn import(&self, db: &Db, _token: &str) -> Result<()> {
        ensure_mempool(db).await
    }
}

impl ChainBroadcast for SimChain {
    fn hash_of(&self, body: &[u8]) -> String {
        super::sha256_hex(body)
    }

    async fn seen(&self, db: &Db, token: &str, tx_hash: &str) -> Result<bool> {
        ensure_mempool(db).await?;
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sim_mempool WHERE token_ticker = $1 AND tx_hash = $2)",
        )
        .bind(token)
        .bind(tx_hash)
        .fetch_one(&db.postgres)
        .await?)
    }

    async fn pending(&self, db: &Db, token: &str, tx_hash: &str) -> Result<bool> {
        ensure_mempool(db).await?;
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM sim_mempool WHERE token_ticker = $1 AND tx_hash = $2 AND NOT mined AND NOT dropped)",
        )
        .bind(token)
        .bind(tx_hash)
        .fetch_one(&db.postgres)
        .await?)
    }

    async fn broadcast(&self, db: &Db, token: &str, body: &[u8]) -> Result<String> {
        ensure_mempool(db).await?;
        let hash = self.hash_of(body);
        sqlx::query("INSERT INTO sim_mempool (tx_hash, token_ticker, body) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
            .bind(&hash)
            .bind(token)
            .bind(body)
            .execute(&db.postgres)
            .await?;
        Ok(hash)
    }
}

async fn source_id(db: &Db, source: &str, token: &str) -> Result<Uuid> {
    sqlx::query_scalar(
        "SELECT id FROM chain_sources WHERE venue_id = $1 AND token_ticker = $2 AND name = $3",
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(source)
    .fetch_optional(&db.postgres)
    .await?
    .ok_or_else(|| ExchangeError::InvalidParameter {
        message: format!("unknown chain source {source} for {token}"),
    })
}

async fn set_block(db: &Db, source_id: Uuid, height: i32, block_hash: &str) -> Result<()> {
    let current: Option<String> = sqlx::query_scalar(
        "SELECT block_hash FROM chain_source_blocks WHERE source_id = $1 AND height = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(source_id)
    .bind(height)
    .fetch_optional(&db.postgres)
    .await?;
    if current.as_deref() != Some(block_hash) {
        sqlx::query(
            "INSERT INTO chain_source_blocks (source_id, height, block_hash) VALUES ($1, $2, $3)",
        )
        .bind(source_id)
        .bind(height)
        .bind(block_hash)
        .execute(&db.postgres)
        .await?;
    }
    Ok(())
}

async fn raise_tip(db: &Db, source_id: Uuid, tip: i32) -> Result<()> {
    let current: Option<i32> = sqlx::query_scalar(
        "SELECT tip_height FROM chain_source_tips WHERE source_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(source_id)
    .fetch_optional(&db.postgres)
    .await?;
    if current.is_none_or(|current| current < tip) {
        sqlx::query("INSERT INTO chain_source_tips (source_id, tip_height) VALUES ($1, $2)")
            .bind(source_id)
            .bind(tip)
            .execute(&db.postgres)
            .await?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct SimObservation {
    pub source: String,
    pub token: String,
    pub tx_hash: String,
    pub output_index: i32,
    pub address: String,
    pub memo: Option<String>,
    pub amount: u128,
    pub block_height: i32,
    pub block_hash: String,
    pub tip_height: i32,
}

/// One source reports one output in one block.
pub async fn sim_observe(db: &Db, observation: &SimObservation) -> Result<i64> {
    let source_id = source_id(db, &observation.source, &observation.token).await?;
    set_block(
        db,
        source_id,
        observation.block_height,
        &observation.block_hash,
    )
    .await?;
    raise_tip(
        db,
        source_id,
        observation.tip_height.max(observation.block_height),
    )
    .await?;
    sqlx::query_scalar(
        r#"
        INSERT INTO chain_observations (source_id, token_ticker, tx_hash, output_index, block_hash, block_height,
                                        address, memo, amount, tip_height)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::numeric, $10)
        RETURNING id
        "#,
    )
    .bind(source_id)
    .bind(&observation.token)
    .bind(&observation.tx_hash)
    .bind(observation.output_index)
    .bind(&observation.block_hash)
    .bind(observation.block_height)
    .bind(&observation.address)
    .bind(&observation.memo)
    .bind(observation.amount.to_string())
    .bind(observation.tip_height.max(observation.block_height))
    .fetch_one(&db.postgres)
    .await
    .map_err(ExchangeError::from_raised)
}

/// Move one source's tip.
pub async fn sim_tip(db: &Db, source: &str, token: &str, tip: i32) -> Result<()> {
    let source_id = source_id(db, source, token).await?;
    raise_tip(db, source_id, tip).await
}

/// Move every source of the token to `tip`.
pub async fn sim_advance(db: &Db, token: &str, tip: i32) -> Result<()> {
    for (source_id, _, _) in chain::source_tips(db, crate::venue::id(), token).await? {
        raise_tip(db, source_id, tip).await?;
    }
    Ok(())
}

/// One source replaces its block at `height` and every block above it. Returns blocks replaced.
pub async fn sim_reorg(
    db: &Db,
    source: &str,
    token: &str,
    height: i32,
    block_hash: &str,
) -> Result<i64> {
    let source_id = source_id(db, source, token).await?;
    let heights: Vec<i32> = sqlx::query_scalar(
        "SELECT DISTINCT height FROM chain_source_blocks WHERE source_id = $1 AND height >= $2 ORDER BY height",
    )
    .bind(source_id)
    .bind(height)
    .fetch_all(&db.postgres)
    .await?;
    let mut replaced = 0;
    set_block(db, source_id, height, block_hash).await?;
    replaced += 1;
    for above in heights.into_iter().filter(|above| *above > height) {
        set_block(
            db,
            source_id,
            above,
            &format!("{block_hash}+{}", above - height),
        )
        .await?;
        replaced += 1;
    }
    Ok(replaced)
}

/// Put a broadcast body into a block on the given sources: a spend from the sending address and,
/// when the destination is a custody address, the matching output.
pub async fn sim_mine(
    db: &Db,
    token: &str,
    tx_hash: &str,
    sources: &[&str],
    height: i32,
    block_hash: &str,
) -> Result<()> {
    ensure_mempool(db).await?;
    let body: Vec<u8> =
        sqlx::query_scalar("SELECT body FROM sim_mempool WHERE token_ticker = $1 AND tx_hash = $2")
            .bind(token)
            .bind(tx_hash)
            .fetch_optional(&db.postgres)
            .await?
            .ok_or_else(|| ExchangeError::InvalidParameter {
                message: format!("{tx_hash} is not in the sim mempool"),
            })?;
    let (from, to, amount, gas) =
        chain::parse_body(&body).ok_or_else(|| ExchangeError::InvalidParameter {
            message: "not a sim body".to_string(),
        })?;
    let to_custody: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM custody_addresses WHERE venue_id = $1 AND token_ticker = $2 AND address = $3)",
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(&to)
    .fetch_one(&db.postgres)
    .await?;
    for source in sources {
        let source_id = source_id(db, source, token).await?;
        set_block(db, source_id, height, block_hash).await?;
        raise_tip(db, source_id, height).await?;
        sqlx::query(
            r#"
            INSERT INTO chain_spends (source_id, token_ticker, tx_hash, address, amount, block_hash, block_height)
            VALUES ($1, $2, $3, $4, $5::numeric, $6, $7)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(source_id)
        .bind(token)
        .bind(tx_hash)
        .bind(&from)
        .bind((amount + gas).to_string())
        .bind(block_hash)
        .bind(height)
        .execute(&db.postgres)
        .await?;
        if to_custody {
            sqlx::query(
                r#"
                INSERT INTO chain_observations (source_id, token_ticker, tx_hash, output_index, block_hash, block_height,
                                                address, amount, tip_height)
                VALUES ($1, $2, $3, 0, $4, $5, $6, $7::numeric, $5)
                ON CONFLICT DO NOTHING
                "#,
            )
            .bind(source_id)
            .bind(token)
            .bind(tx_hash)
            .bind(block_hash)
            .bind(height)
            .bind(&to)
            .bind(amount.to_string())
            .execute(&db.postgres)
            .await?;
        }
    }
    sqlx::query("UPDATE sim_mempool SET mined = TRUE WHERE tx_hash = $1")
        .bind(tx_hash)
        .execute(&db.postgres)
        .await?;
    Ok(())
}

/// The mempool forgets a body that was never mined.
pub async fn sim_drop(db: &Db, tx_hash: &str) -> Result<()> {
    ensure_mempool(db).await?;
    sqlx::query("UPDATE sim_mempool SET dropped = TRUE WHERE tx_hash = $1")
        .bind(tx_hash)
        .execute(&db.postgres)
        .await?;
    Ok(())
}

/// Value leaves a custody address without any request: the reconciliation must see the gap.
#[allow(clippy::too_many_arguments)]
pub async fn sim_external_spend(
    db: &Db,
    source: &str,
    token: &str,
    address: &str,
    amount: u128,
    height: i32,
    block_hash: &str,
) -> Result<String> {
    let source_id = source_id(db, source, token).await?;
    set_block(db, source_id, height, block_hash).await?;
    raise_tip(db, source_id, height).await?;
    let tx_hash = format!("external-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO chain_spends (source_id, token_ticker, tx_hash, address, amount, block_hash, block_height)
         VALUES ($1, $2, $3, $4, $5::numeric, $6, $7)",
    )
    .bind(source_id)
    .bind(token)
    .bind(&tx_hash)
    .bind(address)
    .bind(amount.to_string())
    .bind(block_hash)
    .bind(height)
    .execute(&db.postgres)
    .await?;
    Ok(tx_hash)
}

/// Bodies waiting in the mempool for a token, oldest first.
pub async fn sim_pending(db: &Db, token: &str) -> Result<Vec<String>> {
    ensure_mempool(db).await?;
    let rows = sqlx::query(
        "SELECT tx_hash FROM sim_mempool WHERE token_ticker = $1 AND NOT mined AND NOT dropped ORDER BY created_at",
    )
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    rows.iter().map(|row| Ok(row.try_get("tx_hash")?)).collect()
}
