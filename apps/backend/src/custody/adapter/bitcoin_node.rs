//! Bitcoin Core JSON-RPC. Needs no wallet and no `txindex`.

use std::collections::{BTreeMap, HashMap};

use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::bitcoin;
use super::envelope::Funding;
use super::rpc::{malformed, Rpc, RpcError};
use super::scan::{check_parent, memo_text, Block, Context, Events, SignedTx};
use crate::errors::{ExchangeError, Result};

pub struct Node<'a> {
    ctx: &'a Context,
    rpc: &'a Rpc,
}

fn text<'v>(value: &'v Value, key: &str) -> Result<&'v str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| malformed(key))
}

fn sats(value: &Value) -> Result<u64> {
    let coins = value
        .get("value")
        .and_then(Value::as_f64)
        .filter(|v| (0.0..=21_000_000.0).contains(v))
        .ok_or_else(|| malformed("value"))?;
    Ok((coins * 1e8).round() as u64)
}

fn op_return(script_hex: &str) -> Option<String> {
    let script = hex::decode(script_hex).ok()?;
    let data = match script.as_slice() {
        [0x6a, len @ 1..=75, rest @ ..] if rest.len() == usize::from(*len) => rest,
        [0x6a, 0x4c, len, rest @ ..] if rest.len() == usize::from(*len) => rest,
        _ => return None,
    };
    memo_text(data)
}

/// Net value leaving each input address once change is taken out. The remainder is change that
/// the inputs did not cover.
pub fn net_spends(
    inputs: &[(String, u64)],
    change: &[(String, u64)],
) -> (BTreeMap<String, u64>, u64) {
    let mut left: BTreeMap<String, u64> = BTreeMap::new();
    for (address, value) in inputs {
        *left.entry(address.clone()).or_default() += value;
    }
    let mut uncovered = 0;
    for (address, value) in change {
        let mut rest = *value;
        if let Some(have) = left.get_mut(address) {
            let take = rest.min(*have);
            *have -= take;
            rest -= take;
        }
        for have in left.values_mut() {
            let take = rest.min(*have);
            *have -= take;
            rest -= take;
        }
        uncovered += rest;
    }
    left.retain(|_, value| *value > 0);
    (left, uncovered)
}

impl<'a> Node<'a> {
    pub fn new(ctx: &'a Context, rpc: &'a Rpc) -> Self {
        Self { ctx, rpc }
    }

    pub async fn tip(&self) -> Result<i32> {
        let net = bitcoin::network(&self.ctx.declaration.network_id)
            .ok_or(ExchangeError::CustodyIncomplete)?;
        let info = self.rpc.get("getblockchaininfo", json!([])).await?;
        let chain = text(&info, "chain")?;
        if chain != net.core_chain {
            return Err(ExchangeError::Internal(format!(
                "node is on {chain}, declared {}",
                self.ctx.declaration.network_id
            )));
        }
        if chain != "regtest"
            && info.get("initialblockdownload").and_then(Value::as_bool) == Some(true)
        {
            return Err(ExchangeError::Internal("node is still syncing".into()));
        }
        info.get("blocks")
            .and_then(Value::as_i64)
            .and_then(|h| i32::try_from(h).ok())
            .ok_or_else(|| malformed("blocks"))
    }

    pub async fn hash_at(&self, height: i32) -> Result<String> {
        self.rpc
            .get("getblockhash", json!([height]))
            .await?
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| malformed("block hash"))
    }

    pub async fn apply(
        &self,
        conn: &mut PgConnection,
        source: Uuid,
        height: i32,
        expect_parent: Option<&str>,
    ) -> Result<(Block, bool)> {
        let hash = self.hash_at(height).await?;
        let raw = self.rpc.get("getblock", json!([hash, 2])).await?;
        let block = Block {
            height,
            hash,
            parent: raw
                .get("previousblockhash")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        };
        check_parent(&block, expect_parent)?;
        let txs = raw
            .get("tx")
            .and_then(Value::as_array)
            .ok_or_else(|| malformed("tx"))?;

        let rows: Vec<(String, i32, String, String)> = sqlx::query_as(
            "SELECT tx_hash, output_index, address, value::TEXT FROM chain_utxos
             WHERE source_id = $1 AND spent_by IS NULL",
        )
        .bind(source)
        .fetch_all(&mut *conn)
        .await?;
        let mut unspent: HashMap<(String, i32), (String, u64)> = HashMap::new();
        for (txid, vout, address, value) in rows {
            unspent.insert(
                (txid, vout),
                (address, value.parse().map_err(|_| malformed("utxo"))?),
            );
        }

        let mut events = Events {
            conn,
            source,
            token: &self.ctx.policy.token_ticker,
            block: &block,
            any: false,
        };
        for tx in txs {
            let txid = text(tx, "txid")?;
            let vins = tx
                .get("vin")
                .and_then(Value::as_array)
                .ok_or_else(|| malformed("vin"))?;
            let vouts = tx
                .get("vout")
                .and_then(Value::as_array)
                .ok_or_else(|| malformed("vout"))?;
            let coinbase = vins.first().is_some_and(|v| v.get("coinbase").is_some());

            let mut inputs = Vec::new();
            for vin in vins {
                let (Some(prev), Some(n)) = (
                    vin.get("txid").and_then(Value::as_str),
                    vin.get("vout").and_then(Value::as_i64),
                ) else {
                    continue;
                };
                if unspent.is_empty() {
                    break;
                }
                if let Some(found) = unspent.remove(&(prev.to_string(), n as i32)) {
                    sqlx::query(
                        "UPDATE chain_utxos SET spent_by = $4, spent_height = $5
                         WHERE source_id = $1 AND tx_hash = $2 AND output_index = $3",
                    )
                    .bind(source)
                    .bind(prev)
                    .bind(n as i32)
                    .bind(txid)
                    .bind(height)
                    .execute(&mut *events.conn)
                    .await?;
                    inputs.push(found);
                    events.any = true;
                }
            }

            let mut outputs = Vec::new();
            let mut memo = None;
            for vout in vouts {
                let script = vout
                    .get("scriptPubKey")
                    .ok_or_else(|| malformed("scriptPubKey"))?;
                if self.ctx.policy.requires_memo && memo.is_none() {
                    memo = script
                        .get("hex")
                        .and_then(Value::as_str)
                        .and_then(op_return);
                }
                let Some(address) = script
                    .get("address")
                    .or_else(|| script.pointer("/addresses/0"))
                    .and_then(Value::as_str)
                    .filter(|a| self.ctx.watched.contains(*a))
                else {
                    continue;
                };
                let value = sats(vout)?;
                if value == 0 {
                    continue;
                }
                let n = vout
                    .get("n")
                    .and_then(Value::as_i64)
                    .ok_or_else(|| malformed("n"))? as i32;
                sqlx::query(
                    "INSERT INTO chain_utxos (source_id, tx_hash, output_index, address, value, block_height, coinbase)
                     VALUES ($1, $2, $3, $4, $5::numeric, $6, $7) ON CONFLICT DO NOTHING",
                )
                .bind(source)
                .bind(txid)
                .bind(n)
                .bind(address)
                .bind(value.to_string())
                .bind(height)
                .bind(coinbase)
                .execute(&mut *events.conn)
                .await?;
                unspent.insert((txid.to_string(), n), (address.to_string(), value));
                outputs.push((n, address.to_string(), value));
                events.any = true;
            }

            if inputs.is_empty() {
                for (n, address, value) in &outputs {
                    events
                        .observe(txid, *n, address, (*value).into(), memo.as_deref(), None)
                        .await?;
                }
                continue;
            }
            // Our own transactions pay with output 0 and return change with output 1. In any
            // other spend, whatever comes back to custody is change.
            let own = self.ctx.own.contains_key(txid);
            let mut change = Vec::new();
            for (n, address, value) in &outputs {
                if own && *n == 0 {
                    events
                        .observe(txid, *n, address, (*value).into(), None, None)
                        .await?;
                } else {
                    change.push((address.clone(), *value));
                }
            }
            let (spends, uncovered) = net_spends(&inputs, &change);
            for (address, value) in spends {
                events.spend(txid, &address, value.into()).await?;
            }
            if uncovered > 0 {
                if let Some((n, address, _)) = outputs.last() {
                    events
                        .observe(txid, *n, address, uncovered.into(), None, None)
                        .await?;
                }
            }
        }
        let any = events.any;
        Ok((block, any))
    }
}

pub async fn known(rpc: &Rpc, txid: &str) -> Result<bool> {
    match rpc.call("getmempoolentry", json!([txid])).await {
        Ok(_) => return Ok(true),
        Err(RpcError::Node { code: -5, .. }) => {}
        Err(error) => return Err(error.into()),
    }
    let out = rpc.get("gettxout", json!([txid, 0, false])).await?;
    Ok(!out.is_null())
}

pub async fn send(rpc: &Rpc, tx: &SignedTx) -> Result<()> {
    let sent = rpc
        .get("sendrawtransaction", json!([hex::encode(&tx.raw)]))
        .await?;
    if sent.as_str() != Some(tx.tx_hash.as_str()) {
        return Err(malformed("txid of sent transaction"));
    }
    Ok(())
}

/// An input of `tx` was spent by another transaction at final depth on this source.
pub async fn conflicted(
    db: &crate::db::Db,
    source: Uuid,
    tx: &SignedTx,
    depth: i64,
) -> Result<bool> {
    let Funding::Bitcoin { inputs } = &tx.envelope.funding else {
        return Ok(false);
    };
    for input in inputs {
        let hit: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM chain_utxos u JOIN chain_scan_cursors c ON c.source_id = u.source_id
             WHERE u.source_id = $1 AND u.tx_hash = $2 AND u.output_index = $3
               AND u.spent_by IS NOT NULL AND u.spent_by <> $4 AND c.height - u.spent_height + 1 >= $5)",
        )
        .bind(source)
        .bind(&input.txid)
        .bind(input.vout as i32)
        .bind(&tx.tx_hash)
        .bind(depth)
        .fetch_one(&db.postgres)
        .await?;
        if hit {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_is_netted_out() {
        let inputs = vec![("a".to_string(), 700), ("b".to_string(), 500)];
        let (spends, rest) = net_spends(&inputs, &[("hot".to_string(), 600)]);
        assert_eq!(spends.values().sum::<u64>(), 600);
        assert_eq!(rest, 0);
        assert_eq!(op_return("6a03313233").as_deref(), Some("123"));
    }
}
