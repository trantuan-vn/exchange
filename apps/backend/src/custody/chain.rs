//! What the block sources report, and how several sources agree.
//!
//! Adapters write `chain_source_blocks`, `chain_source_tips`, `chain_observations` and
//! `chain_spends`. The latest block row of a source at a height is the block that source has there
//! now, so an observation is live while its `block_hash` is still that block.

use std::collections::{BTreeMap, BTreeSet};

use sqlx::{Executor, Postgres, Row};
use uuid::Uuid;

use super::atoms;
use crate::db::Db;
use crate::errors::{ExchangeError, Result};

/// Reads blocks from one source into the observation tables. The `sim` source writes them
/// directly from tests, so its import is empty.
#[allow(async_fn_in_trait)]
pub trait ChainSource {
    async fn import(&self, db: &Db, token: &str) -> Result<()>;
}

/// Sends signed bodies. `seen` is true for any hash the network has been given, mined or not;
/// `pending` only while it waits in the mempool.
#[allow(async_fn_in_trait)]
pub trait ChainBroadcast {
    fn hash_of(&self, body: &[u8]) -> String;
    /// Hash of a signed body, for chains where the hash covers the signature.
    async fn signed_hash(&self, _db: &Db, _token: &str, _id: Uuid, body: &[u8]) -> Result<String> {
        Ok(self.hash_of(body))
    }
    /// Whether one refused broadcast leaves the rest of the pass running.
    fn isolates_failures(&self) -> bool {
        false
    }
    async fn seen(&self, db: &Db, token: &str, tx_hash: &str) -> Result<bool>;
    async fn pending(&self, db: &Db, token: &str, tx_hash: &str) -> Result<bool>;
    async fn broadcast(&self, db: &Db, token: &str, body: &[u8]) -> Result<String>;
}

/// `custodyd` without a chain adapter: observes nothing and refuses to broadcast.
pub struct Unconfigured;

impl ChainSource for Unconfigured {
    async fn import(&self, _db: &Db, _token: &str) -> Result<()> {
        Ok(())
    }
}

impl ChainBroadcast for Unconfigured {
    fn hash_of(&self, body: &[u8]) -> String {
        super::sha256_hex(body)
    }

    async fn seen(&self, _db: &Db, _token: &str, _tx_hash: &str) -> Result<bool> {
        Ok(false)
    }

    async fn pending(&self, _db: &Db, _token: &str, _tx_hash: &str) -> Result<bool> {
        Ok(false)
    }

    async fn broadcast(&self, _db: &Db, token: &str, _body: &[u8]) -> Result<String> {
        Err(ExchangeError::Internal(format!(
            "no chain adapter configured for {token}"
        )))
    }
}

/// Unsigned body of a customer withdrawal on the sim chain. Built once per attempt.
pub fn withdrawal_body(
    attempt_id: Uuid,
    from: &str,
    destination: &str,
    amount: u128,
    gas: u128,
    nonce: i64,
) -> Vec<u8> {
    format!("sim:{attempt_id}:{from}:{destination}:{amount}:{gas}:{nonce}").into_bytes()
}

/// Unsigned body of a move between two custody addresses. The venue pays no gas on the sim chain.
pub fn wallet_transfer_body(transfer_id: Uuid, from: &str, to: &str, amount: u128) -> Vec<u8> {
    format!("sim:{transfer_id}:{from}:{to}:{amount}:0:0").into_bytes()
}

/// `(from, to, amount, gas)` of a sim body.
pub fn parse_body(body: &[u8]) -> Option<(String, String, u128, u128)> {
    let text = std::str::from_utf8(body).ok()?;
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() != 7 || parts[0] != "sim" {
        return None;
    }
    Some((
        parts[2].to_string(),
        parts[3].to_string(),
        parts[4].parse().ok()?,
        parts[5].parse().ok()?,
    ))
}

#[derive(Debug, Clone)]
pub struct Observation {
    pub source_id: Uuid,
    pub tx_hash: String,
    pub output_index: i32,
    pub block_hash: String,
    pub block_height: i64,
    pub address: String,
    pub memo: Option<String>,
    pub amount: u128,
    pub live: bool,
    pub confirmations: i64,
}

#[derive(Debug, Clone)]
pub struct Spend {
    pub source_id: Uuid,
    pub tx_hash: String,
    pub address: String,
    pub amount: u128,
    pub live: bool,
    pub confirmations: i64,
}

const CURRENT: &str = r#"
    tips AS (
        SELECT DISTINCT ON (t.source_id) t.source_id, t.tip_height
        FROM chain_source_tips t
        JOIN chain_sources s ON s.id = t.source_id
        WHERE s.venue_id = $1 AND s.token_ticker = $2
        ORDER BY t.source_id, t.id DESC
    ),
    blocks AS (
        SELECT DISTINCT ON (b.source_id, b.height) b.source_id, b.height, b.block_hash
        FROM chain_source_blocks b
        JOIN chain_sources s ON s.id = b.source_id
        WHERE s.venue_id = $1 AND s.token_ticker = $2
        ORDER BY b.source_id, b.height, b.id DESC
    )
"#;

pub async fn observations<'e, E>(
    executor: E,
    venue_id: &str,
    token: &str,
) -> Result<Vec<Observation>>
where
    E: Executor<'e, Database = Postgres>,
{
    let sql = format!(
        r#"
        WITH {CURRENT}
        SELECT o.source_id, o.tx_hash, o.output_index, o.block_hash, o.block_height, o.address, o.memo,
               o.amount::TEXT AS amount,
               (bl.block_hash IS NULL OR bl.block_hash = o.block_hash) AS live,
               (GREATEST(COALESCE(tips.tip_height, o.tip_height), o.tip_height) - o.block_height + 1)::BIGINT
                   AS confirmations
        FROM chain_observations o
        JOIN chain_sources s ON s.id = o.source_id
        LEFT JOIN blocks bl ON bl.source_id = o.source_id AND bl.height = o.block_height
        LEFT JOIN tips ON tips.source_id = o.source_id
        WHERE s.venue_id = $1 AND o.token_ticker = $2
        ORDER BY o.id
        "#
    );
    let rows = sqlx::query(&sql)
        .bind(venue_id)
        .bind(token)
        .fetch_all(executor)
        .await?;
    rows.iter()
        .map(|row| {
            Ok(Observation {
                source_id: row.try_get("source_id")?,
                tx_hash: row.try_get("tx_hash")?,
                output_index: row.try_get("output_index")?,
                block_hash: row.try_get("block_hash")?,
                block_height: i64::from(row.try_get::<i32, _>("block_height")?),
                address: row.try_get("address")?,
                memo: row.try_get("memo")?,
                amount: atoms(row, "amount")?,
                live: row.try_get("live")?,
                confirmations: row.try_get("confirmations")?,
            })
        })
        .collect()
}

pub async fn spends<'e, E>(executor: E, venue_id: &str, token: &str) -> Result<Vec<Spend>>
where
    E: Executor<'e, Database = Postgres>,
{
    let sql = format!(
        r#"
        WITH {CURRENT}
        SELECT sp.source_id, sp.tx_hash, sp.address, sp.amount::TEXT AS amount,
               (bl.block_hash IS NULL OR bl.block_hash = sp.block_hash) AS live,
               (COALESCE(tips.tip_height, sp.block_height) - sp.block_height + 1)::BIGINT AS confirmations
        FROM chain_spends sp
        JOIN chain_sources s ON s.id = sp.source_id
        LEFT JOIN blocks bl ON bl.source_id = sp.source_id AND bl.height = sp.block_height
        LEFT JOIN tips ON tips.source_id = sp.source_id
        WHERE s.venue_id = $1 AND sp.token_ticker = $2
        ORDER BY sp.id
        "#
    );
    let rows = sqlx::query(&sql)
        .bind(venue_id)
        .bind(token)
        .fetch_all(executor)
        .await?;
    rows.iter()
        .map(|row| {
            Ok(Spend {
                source_id: row.try_get("source_id")?,
                tx_hash: row.try_get("tx_hash")?,
                address: row.try_get("address")?,
                amount: atoms(row, "amount")?,
                live: row.try_get("live")?,
                confirmations: row.try_get("confirmations")?,
            })
        })
        .collect()
}

/// Source ids of a token, with their current tips.
pub async fn source_tips(db: &Db, venue_id: &str, token: &str) -> Result<Vec<(Uuid, String, i64)>> {
    let rows = sqlx::query(
        r#"
        SELECT s.id, s.name,
               COALESCE((SELECT tip_height FROM chain_source_tips t WHERE t.source_id = s.id ORDER BY t.id DESC LIMIT 1), 0)::BIGINT AS tip
        FROM chain_sources s
        WHERE s.venue_id = $1 AND s.token_ticker = $2
        ORDER BY s.name
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    rows.iter()
        .map(|row| {
            Ok((
                row.try_get("id")?,
                row.try_get("name")?,
                row.try_get("tip")?,
            ))
        })
        .collect()
}

/// What the sources say about one output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Agreement {
    /// At least `min_sources` live reports of the same block, address and amount, and no
    /// source contradicts them. `confirmations` is the smallest among the agreeing sources.
    Agreed {
        address: String,
        memo: Option<String>,
        amount: u128,
        block_hash: String,
        confirmations: i64,
    },
    /// Live reports differ, or one source dropped a block another still has.
    Disagree,
    /// Too few sources so far.
    Single,
    /// Every source that saw it has dropped the block.
    Gone,
}

pub fn agreement(reports: &[&Observation], min_sources: usize) -> Agreement {
    let live: Vec<&&Observation> = reports.iter().filter(|report| report.live).collect();
    if live.is_empty() {
        return if reports.is_empty() {
            Agreement::Single
        } else {
            Agreement::Gone
        };
    }
    let tuples: BTreeSet<(&str, &str, u128)> = live
        .iter()
        .map(|report| {
            (
                report.block_hash.as_str(),
                report.address.as_str(),
                report.amount,
            )
        })
        .collect();
    if tuples.len() > 1 {
        return Agreement::Disagree;
    }
    let live_sources: BTreeSet<Uuid> = live.iter().map(|report| report.source_id).collect();
    if reports
        .iter()
        .any(|report| !report.live && !live_sources.contains(&report.source_id))
    {
        return Agreement::Disagree;
    }
    if live_sources.len() < min_sources.max(1) {
        return Agreement::Single;
    }
    let first = live[0];
    Agreement::Agreed {
        address: first.address.clone(),
        memo: first.memo.clone(),
        amount: first.amount,
        block_hash: first.block_hash.clone(),
        confirmations: live
            .iter()
            .map(|report| report.confirmations)
            .min()
            .unwrap_or(0),
    }
}

/// Observations grouped by `(tx_hash, output_index)`.
pub fn by_output(observations: &[Observation]) -> BTreeMap<(String, i32), Vec<&Observation>> {
    let mut grouped: BTreeMap<(String, i32), Vec<&Observation>> = BTreeMap::new();
    for observation in observations {
        grouped
            .entry((observation.tx_hash.clone(), observation.output_index))
            .or_default()
            .push(observation);
    }
    grouped
}

/// State of an outgoing transaction across the sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpendState {
    /// No live report on any source.
    Absent,
    /// Live on at least one source, but not on `min_sources` at final depth.
    Shallow,
    /// Live on `min_sources` sources at `confirmations_final` or deeper. `amount` includes gas.
    Final { amount: u128 },
}

pub fn spend_state(
    spends: &[Spend],
    tx_hash: &str,
    min_sources: usize,
    confirmations_final: i64,
) -> SpendState {
    let live: Vec<&Spend> = spends
        .iter()
        .filter(|spend| spend.tx_hash == tx_hash && spend.live)
        .collect();
    if live.is_empty() {
        return SpendState::Absent;
    }
    let deep: BTreeSet<Uuid> = live
        .iter()
        .filter(|spend| spend.confirmations >= confirmations_final)
        .map(|spend| spend.source_id)
        .collect();
    if deep.len() >= min_sources.max(1) {
        let amount = live
            .iter()
            .filter(|spend| spend.source_id == live[0].source_id)
            .map(|spend| spend.amount)
            .sum();
        SpendState::Final { amount }
    } else {
        SpendState::Shallow
    }
}
