//! Shared block scan. Every source of a token is read up to the same height. A failure on any
//! source stops the pass for that token, so reconciliation never runs on a partial view.

use std::collections::{HashMap, HashSet};

use sqlx::{PgConnection, Row};
use uuid::Uuid;

use super::envelope::Envelope;
use super::rpc::Rpc;
use super::{bitcoin_node, evm_node, Declaration, Family};
use crate::custody::policy::AssetPolicy;
use crate::db::Db;
use crate::errors::{ExchangeError, Result};

/// Blocks read per source in one pass.
const BATCH: i32 = 200;

pub struct Source {
    pub id: Uuid,
    pub name: String,
    pub rpc: Rpc,
}

pub struct SignedTx {
    pub subject_id: Uuid,
    pub tx_hash: String,
    pub envelope: Envelope,
    pub raw: Vec<u8>,
}

pub struct Context {
    pub policy: AssetPolicy,
    pub declaration: Declaration,
    pub decimals: i32,
    pub watched: HashSet<String>,
    pub operating: HashSet<String>,
    pub own: HashMap<String, SignedTx>,
}

pub struct Block {
    pub height: i32,
    pub hash: String,
    pub parent: String,
}

pub async fn sources(db: &Db, token: &str) -> Result<Vec<Source>> {
    let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT id, name, rpc_url FROM chain_sources WHERE venue_id = $1 AND token_ticker = $2 ORDER BY name",
    )
    .bind(crate::venue::id())
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    rows.into_iter()
        .map(|(id, name, url)| {
            let url = url.ok_or(ExchangeError::CustodyIncomplete)?;
            Ok(Source {
                id,
                rpc: Rpc::new(&name, &url),
                name,
            })
        })
        .collect()
}

pub fn signed_from_row(row: &sqlx::postgres::PgRow) -> Result<SignedTx> {
    let body: Vec<u8> = row.try_get("body")?;
    Ok(SignedTx {
        subject_id: row.try_get("subject_id")?,
        tx_hash: row.try_get("tx_hash")?,
        envelope: Envelope::decode(&body)
            .ok_or_else(|| ExchangeError::Internal("stored chain body is unreadable".into()))?,
        raw: row.try_get("raw")?,
    })
}

pub const SIGNED_COLUMNS: &str = "id, kind, subject_id, tx_hash, body, raw";

pub async fn signed_by_hash(db: &Db, token: &str, hash: &str) -> Result<Option<SignedTx>> {
    let row = sqlx::query(&format!(
        "SELECT {SIGNED_COLUMNS} FROM chain_signed_txs WHERE venue_id = $1 AND token_ticker = $2 AND tx_hash = $3"
    ))
    .bind(crate::venue::id())
    .bind(token)
    .bind(hash)
    .fetch_optional(&db.postgres)
    .await?;
    row.as_ref().map(signed_from_row).transpose()
}

async fn context(db: &Db, policy: &AssetPolicy, declaration: &Declaration) -> Result<Context> {
    let venue = crate::venue::id();
    let token = &policy.token_ticker;
    let decimals: i32 = sqlx::query_scalar("SELECT decimals::INT FROM tokens WHERE ticker = $1")
        .bind(token)
        .fetch_one(&db.postgres)
        .await?;
    let rows: Vec<(String, bool)> = sqlx::query_as(
        "SELECT address, account_id IS NULL FROM custody_addresses
         WHERE venue_id = $1 AND token_ticker = $2 AND key_path IS NOT NULL",
    )
    .bind(venue)
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    let own = sqlx::query(&format!(
        "SELECT {SIGNED_COLUMNS} FROM chain_signed_txs WHERE venue_id = $1 AND token_ticker = $2"
    ))
    .bind(venue)
    .bind(token)
    .fetch_all(&db.postgres)
    .await?
    .iter()
    .map(|row| signed_from_row(row).map(|tx| (tx.tx_hash.clone(), tx)))
    .collect::<Result<_>>()?;
    Ok(Context {
        policy: policy.clone(),
        declaration: declaration.clone(),
        decimals,
        operating: rows.iter().filter(|r| r.1).map(|r| r.0.clone()).collect(),
        watched: rows.into_iter().map(|r| r.0).collect(),
        own,
    })
}

enum Node<'a> {
    Bitcoin(bitcoin_node::Node<'a>),
    Evm(evm_node::Node<'a>),
}

impl Node<'_> {
    async fn tip(&self) -> Result<i32> {
        match self {
            Self::Bitcoin(n) => n.tip().await,
            Self::Evm(n) => n.tip().await,
        }
    }

    async fn hash_at(&self, height: i32) -> Result<String> {
        match self {
            Self::Bitcoin(n) => n.hash_at(height).await,
            Self::Evm(n) => n.hash_at(height).await,
        }
    }

    /// Fetch one block and write what it holds. Returns the block and whether it held anything.
    async fn apply(
        &self,
        conn: &mut PgConnection,
        source: Uuid,
        height: i32,
        expect_parent: Option<&str>,
    ) -> Result<(Block, bool)> {
        match self {
            Self::Bitcoin(n) => n.apply(conn, source, height, expect_parent).await,
            Self::Evm(n) => n.apply(conn, source, height, expect_parent).await,
        }
    }

    async fn finish(&self, db: &Db, source: Uuid, height: i32) -> Result<()> {
        match self {
            Self::Bitcoin(_) => Ok(()),
            Self::Evm(n) => n.finish(db, source, height).await,
        }
    }
}

pub fn check_parent(block: &Block, expect: Option<&str>) -> Result<()> {
    match expect {
        Some(parent) if parent != block.parent => Err(ExchangeError::Internal(format!(
            "chain moved while reading block {}",
            block.height
        ))),
        _ => Ok(()),
    }
}

pub async fn import(db: &Db, policy: &AssetPolicy, declaration: &Declaration) -> Result<()> {
    let ctx = context(db, policy, declaration).await?;
    let sources = sources(db, &policy.token_ticker).await?;
    if sources.len() < policy.min_sources {
        return Err(ExchangeError::CustodyIncomplete);
    }
    let nodes: Vec<Node> = sources
        .iter()
        .map(|s| match declaration.family {
            Family::Bitcoin => Node::Bitcoin(bitcoin_node::Node::new(&ctx, &s.rpc)),
            _ => Node::Evm(evm_node::Node::new(&ctx, &s.rpc)),
        })
        .collect();
    let mut tips = Vec::with_capacity(nodes.len());
    for node in &nodes {
        tips.push(node.tip().await?);
    }
    let tip = tips.iter().copied().min().unwrap_or(0);

    let known: Option<i32> = sqlx::query_scalar(
        "SELECT MIN(c.start_height) FROM chain_scan_cursors c JOIN chain_sources s ON s.id = c.source_id
         WHERE s.venue_id = $1 AND s.token_ticker = $2",
    )
    .bind(crate::venue::id())
    .bind(&policy.token_ticker)
    .fetch_one(&db.postgres)
    .await?;
    let start = known.unwrap_or(tip);

    let mut cursors = Vec::with_capacity(sources.len());
    for ((source, node), own_tip) in sources.iter().zip(&nodes).zip(tips) {
        sqlx::query(
            "INSERT INTO chain_scan_cursors (source_id, start_height, height, block_hash)
             VALUES ($1, $2, $2 - 1, '') ON CONFLICT DO NOTHING",
        )
        .bind(source.id)
        .bind(start)
        .execute(&db.postgres)
        .await?;
        let (height, hash): (i32, String) = sqlx::query_as(
            "SELECT height, block_hash FROM chain_scan_cursors WHERE source_id = $1",
        )
        .bind(source.id)
        .fetch_one(&db.postgres)
        .await?;
        let cursor = if height >= start && (height > own_tip || node.hash_at(height).await? != hash)
        {
            rewind(db, node, source, start, height.min(own_tip)).await?
        } else {
            (height, hash)
        };
        cursors.push(cursor);
    }

    let lowest = cursors.iter().map(|c| c.0).min().unwrap_or(tip);
    let target = tip.min(lowest.saturating_add(BATCH));
    for ((source, node), (mut height, mut hash)) in sources.iter().zip(&nodes).zip(cursors) {
        while height < target {
            let next = height + 1;
            let mut tx = db.postgres.begin().await?;
            let parent = (height >= start).then_some(hash.as_str());
            let (block, active) = node.apply(&mut tx, source.id, next, parent).await?;
            // Checkpoints bound how far a reorg has to rescan.
            let checkpoint = next == start || next % BATCH == 0;
            if active || checkpoint || current_block(&mut tx, source.id, next).await?.is_some() {
                set_block(&mut tx, source.id, next, &block.hash).await?;
            }
            set_cursor(&mut tx, source.id, next, &block.hash).await?;
            tx.commit().await?;
            height = next;
            hash = block.hash;
        }
        if target == tip {
            node.finish(db, source.id, height).await?;
        }
    }
    if target < tip {
        return Err(ExchangeError::Internal(format!(
            "{} is catching up: block {target} of {tip}",
            policy.token_ticker
        )));
    }
    let mut tx = db.postgres.begin().await?;
    for source in &sources {
        let current: Option<i32> = sqlx::query_scalar(
            "SELECT tip_height FROM chain_source_tips WHERE source_id = $1 ORDER BY id DESC LIMIT 1",
        )
        .bind(source.id)
        .fetch_optional(&mut *tx)
        .await?;
        if current != Some(tip) {
            sqlx::query("INSERT INTO chain_source_tips (source_id, tip_height) VALUES ($1, $2)")
                .bind(source.id)
                .bind(tip)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Go back to the newest recorded block the source still has.
async fn rewind(
    db: &Db,
    node: &Node<'_>,
    source: &Source,
    start: i32,
    from: i32,
) -> Result<(i32, String)> {
    let recorded: Vec<(i32, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (height) height, block_hash FROM chain_source_blocks
         WHERE source_id = $1 ORDER BY height DESC, id DESC",
    )
    .bind(source.id)
    .fetch_all(&db.postgres)
    .await?;
    let mut keep = (start - 1, String::new());
    for (height, hash) in &recorded {
        if *height >= start && *height <= from && node.hash_at(*height).await? == *hash {
            keep = (*height, hash.clone());
            break;
        }
    }
    log::warn!(
        "source {} reorganized; rescanning after block {}",
        source.name,
        keep.0
    );
    let mut tx = db.postgres.begin().await?;
    for (height, _) in recorded.iter().filter(|(h, _)| *h > keep.0) {
        set_block(&mut tx, source.id, *height, "orphaned").await?;
    }
    sqlx::query("DELETE FROM chain_utxos WHERE source_id = $1 AND block_height > $2")
        .bind(source.id)
        .bind(keep.0)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE chain_utxos SET spent_by = NULL, spent_height = NULL WHERE source_id = $1 AND spent_height > $2",
    )
    .bind(source.id)
    .bind(keep.0)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM chain_accounts WHERE source_id = $1")
        .bind(source.id)
        .execute(&mut *tx)
        .await?;
    set_cursor(&mut tx, source.id, keep.0, &keep.1).await?;
    tx.commit().await?;
    Ok(keep)
}

async fn set_cursor(conn: &mut PgConnection, source: Uuid, height: i32, hash: &str) -> Result<()> {
    sqlx::query(
        "UPDATE chain_scan_cursors SET height = $2, block_hash = $3, updated_at = CURRENT_TIMESTAMP WHERE source_id = $1",
    )
    .bind(source)
    .bind(height)
    .bind(hash)
    .execute(conn)
    .await?;
    Ok(())
}

async fn current_block(
    conn: &mut PgConnection,
    source: Uuid,
    height: i32,
) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT block_hash FROM chain_source_blocks WHERE source_id = $1 AND height = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(source)
    .bind(height)
    .fetch_optional(conn)
    .await?)
}

async fn set_block(conn: &mut PgConnection, source: Uuid, height: i32, hash: &str) -> Result<()> {
    if current_block(conn, source, height).await?.as_deref() != Some(hash) {
        sqlx::query(
            "INSERT INTO chain_source_blocks (source_id, height, block_hash) VALUES ($1, $2, $3)",
        )
        .bind(source)
        .bind(height)
        .bind(hash)
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Writer for the events of one block of one source.
pub struct Events<'a> {
    pub conn: &'a mut PgConnection,
    pub source: Uuid,
    pub token: &'a str,
    pub block: &'a Block,
    pub any: bool,
}

impl Events<'_> {
    async fn relocate(&mut self, tx_hash: &str) -> Result<()> {
        sqlx::query("SELECT chain_event_relocate($1, $2, $3, $4)")
            .bind(self.source)
            .bind(tx_hash)
            .bind(&self.block.hash)
            .bind(self.block.height)
            .execute(&mut *self.conn)
            .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn observe(
        &mut self,
        tx_hash: &str,
        index: i32,
        address: &str,
        amount: u128,
        memo: Option<&str>,
        counterparty: Option<&str>,
    ) -> Result<()> {
        self.any = true;
        let inserted = sqlx::query(
            "INSERT INTO chain_observations (source_id, token_ticker, tx_hash, output_index, block_hash,
                block_height, address, memo, amount, tip_height, counterparty_address)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::numeric, $6, $10) ON CONFLICT DO NOTHING",
        )
        .bind(self.source)
        .bind(self.token)
        .bind(tx_hash)
        .bind(index)
        .bind(&self.block.hash)
        .bind(self.block.height)
        .bind(address)
        .bind(memo)
        .bind(amount.to_string())
        .bind(counterparty)
        .execute(&mut *self.conn)
        .await?;
        if inserted.rows_affected() == 0 {
            self.relocate(tx_hash).await?;
        }
        Ok(())
    }

    pub async fn spend(&mut self, tx_hash: &str, address: &str, amount: u128) -> Result<()> {
        if amount == 0 {
            return Ok(());
        }
        self.any = true;
        let inserted = sqlx::query(
            "INSERT INTO chain_spends (source_id, token_ticker, tx_hash, address, amount, block_hash, block_height)
             VALUES ($1, $2, $3, $4, $5::numeric, $6, $7) ON CONFLICT DO NOTHING",
        )
        .bind(self.source)
        .bind(self.token)
        .bind(tx_hash)
        .bind(address)
        .bind(amount.to_string())
        .bind(&self.block.hash)
        .bind(self.block.height)
        .execute(&mut *self.conn)
        .await?;
        if inserted.rows_affected() == 0 {
            self.relocate(tx_hash).await?;
        }
        Ok(())
    }
}

/// Memo text carried in transaction data.
pub fn memo_text(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    (!text.is_empty() && text.len() <= 80 && !text.chars().any(char::is_control))
        .then(|| text.to_string())
}
