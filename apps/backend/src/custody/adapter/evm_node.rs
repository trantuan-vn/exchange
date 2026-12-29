//! EVM JSON-RPC. Native coin is read from top-level transactions; tokens from `Transfer` logs.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::envelope::Funding;
use super::evm;
use super::rpc::{malformed, Rpc};
use super::scan::{check_parent, memo_text, Block, Context, Events, SignedTx};
use crate::db::Db;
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

fn lower(value: &Value, key: &str) -> Result<String> {
    Ok(text(value, key)?.to_ascii_lowercase())
}

fn quantity(value: &Value) -> Option<u128> {
    let digits = value.as_str()?.strip_prefix("0x")?.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    u128::from_str_radix(digits, 16).ok()
}

fn field(value: &Value, key: &str) -> Result<u128> {
    value
        .get(key)
        .and_then(quantity)
        .ok_or_else(|| malformed(key))
}

fn tag(height: i32) -> String {
    format!("0x{height:x}")
}

fn topic_address(topic: &str) -> Option<String> {
    let digits = topic.strip_prefix("0x")?;
    (digits.len() == 64).then(|| format!("0x{}", digits[24..].to_ascii_lowercase()))
}

/// Amounts above what the ledger holds cannot be real balances of a custody token.
fn ledger_amount(value: &Value) -> Option<u128> {
    quantity(value).filter(|v| *v > 0 && *v <= i128::MAX as u128)
}

impl<'a> Node<'a> {
    pub fn new(ctx: &'a Context, rpc: &'a Rpc) -> Self {
        Self { ctx, rpc }
    }

    async fn eth_call(&self, contract: &str, data: &str, at: &str) -> Result<Value> {
        self.rpc
            .get("eth_call", json!([{ "to": contract, "data": data }, at]))
            .await
    }

    pub async fn tip(&self) -> Result<i32> {
        let declared = evm::chain_id(&self.ctx.declaration.network_id)
            .ok_or(ExchangeError::CustodyIncomplete)?;
        let actual = quantity(&self.rpc.get("eth_chainId", json!([])).await?)
            .ok_or_else(|| malformed("chain id"))?;
        if actual != u128::from(declared) {
            return Err(ExchangeError::Internal(format!(
                "node is on eip155:{actual}, declared eip155:{declared}"
            )));
        }
        if let Some(contract) = &self.ctx.declaration.contract {
            let decimals = quantity(&self.eth_call(contract, "0x313ce567", "latest").await?);
            if decimals != Some(self.ctx.decimals as u128) {
                return Err(ExchangeError::Internal(format!(
                    "contract decimals {decimals:?} differ from token decimals {}",
                    self.ctx.decimals
                )));
            }
        }
        quantity(&self.rpc.get("eth_blockNumber", json!([])).await?)
            .and_then(|h| i32::try_from(h).ok())
            .ok_or_else(|| malformed("block number"))
    }

    pub async fn hash_at(&self, height: i32) -> Result<String> {
        let block = self
            .rpc
            .get("eth_getBlockByNumber", json!([tag(height), false]))
            .await?;
        lower(&block, "hash")
    }

    async fn receipt(&self, hash: &str, block: &Block) -> Result<(Value, bool)> {
        let receipt = self
            .rpc
            .get("eth_getTransactionReceipt", json!([hash]))
            .await?;
        if lower(&receipt, "blockHash")? != block.hash {
            return Err(malformed("receipt is from another block"));
        }
        let ok = field(&receipt, "status")? == 1;
        if !ok && self.ctx.own.contains_key(hash) {
            return Err(ExchangeError::Internal(format!(
                "custody transaction {hash} reverted on chain"
            )));
        }
        Ok((receipt, ok))
    }

    pub async fn apply(
        &self,
        conn: &mut PgConnection,
        source: Uuid,
        height: i32,
        expect_parent: Option<&str>,
    ) -> Result<(Block, bool)> {
        let contract = self.ctx.declaration.contract.as_deref();
        let raw = self
            .rpc
            .get(
                "eth_getBlockByNumber",
                json!([tag(height), contract.is_none()]),
            )
            .await?;
        let block = Block {
            height,
            hash: lower(&raw, "hash")?,
            parent: lower(&raw, "parentHash")?,
        };
        check_parent(&block, expect_parent)?;
        let txs = raw
            .get("transactions")
            .and_then(Value::as_array)
            .ok_or_else(|| malformed("transactions"))?;
        let mut events = Events {
            conn,
            source,
            token: &self.ctx.policy.token_ticker,
            block: &block,
            any: false,
        };
        let watched = &self.ctx.watched;
        let mut touched = BTreeSet::new();

        if let Some(contract) = contract {
            for tx in txs {
                let hash = tx.as_str().unwrap_or("").to_ascii_lowercase();
                if self.ctx.own.contains_key(&hash) {
                    self.receipt(&hash, &block).await?;
                }
            }
            let logs = self
                .rpc
                .get(
                    "eth_getLogs",
                    json!([{ "blockHash": block.hash, "address": contract, "topics": [evm::TRANSFER_TOPIC] }]),
                )
                .await?;
            let mut spends: BTreeMap<(String, String), u128> = BTreeMap::new();
            let mut ordinals: BTreeMap<String, i32> = BTreeMap::new();
            for log in logs.as_array().ok_or_else(|| malformed("logs"))? {
                if lower(log, "address")? != contract || lower(log, "blockHash")? != block.hash {
                    continue;
                }
                let topics: Vec<&str> = log
                    .get("topics")
                    .and_then(Value::as_array)
                    .map(|t| t.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                // Four topics is an ERC-721 transfer.
                if topics.len() != 3 || !topics[0].eq_ignore_ascii_case(evm::TRANSFER_TOPIC) {
                    continue;
                }
                let (Some(from), Some(to), Some(amount)) = (
                    topic_address(topics[1]),
                    topic_address(topics[2]),
                    log.get("data").and_then(ledger_amount),
                ) else {
                    continue;
                };
                let hash = lower(log, "transactionHash")?;
                // Counted within the transaction so a reorg keeps the index. Index 0 is kept
                // for native coin of the same transaction.
                let ordinal = ordinals.entry(hash.clone()).or_default();
                *ordinal += 1;
                // Each contract has its own range, since deposits are unique per transaction.
                let h = evm::keccak(contract.as_bytes());
                let range = i32::from(u16::from_be_bytes([h[0], h[1]])) << 14;
                let index = range + *ordinal;
                if watched.contains(&to) {
                    events
                        .observe(&hash, index, &to, amount, None, Some(&from))
                        .await?;
                    touched.insert(to);
                }
                if watched.contains(&from) {
                    touched.insert(from.clone());
                    *spends.entry((hash, from)).or_default() += amount;
                }
            }
            for ((hash, from), amount) in spends {
                events.spend(&hash, &from, amount).await?;
            }
        } else {
            for tx in txs {
                let from = lower(tx, "from")?;
                let to = tx
                    .get("to")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let value = tx.get("value").and_then(ledger_amount).unwrap_or(0);
                let incoming = watched.contains(&to) && value > 0;
                let outgoing = watched.contains(&from);
                if !incoming && !outgoing {
                    continue;
                }
                let hash = lower(tx, "hash")?;
                let (receipt, ok) = self.receipt(&hash, &block).await?;
                let moved = if ok { value } else { 0 };
                if incoming && ok {
                    let memo = if self.ctx.policy.requires_memo {
                        tx.get("input")
                            .and_then(Value::as_str)
                            .and_then(|d| hex::decode(d.trim_start_matches("0x")).ok())
                            .and_then(|d| memo_text(&d))
                    } else {
                        None
                    };
                    events
                        .observe(&hash, 0, &to, value, memo.as_deref(), Some(&from))
                        .await?;
                    touched.insert(to);
                }
                if outgoing {
                    let price =
                        field(&receipt, "effectiveGasPrice").or_else(|_| field(tx, "gasPrice"))?;
                    let gas = field(&receipt, "gasUsed")?.saturating_mul(price);
                    events
                        .spend(&hash, &from, moved.saturating_add(gas))
                        .await?;
                    touched.insert(from);
                }
            }
        }
        // Drop stale account rows; `finish` reads them again.
        for address in touched {
            sqlx::query("DELETE FROM chain_accounts WHERE source_id = $1 AND address = $2")
                .bind(source)
                .bind(address)
                .execute(&mut *events.conn)
                .await?;
        }
        let any = events.any;
        Ok((block, any))
    }

    /// Read balance and nonce of every address that has held funds.
    pub async fn finish(&self, db: &Db, source: Uuid, height: i32) -> Result<()> {
        let have: HashSet<String> =
            sqlx::query_scalar("SELECT address FROM chain_accounts WHERE source_id = $1")
                .bind(source)
                .fetch_all(&db.postgres)
                .await?
                .into_iter()
                .collect();
        let mut wanted: BTreeSet<String> = sqlx::query_scalar(
            "SELECT DISTINCT address FROM chain_observations WHERE source_id = $1",
        )
        .bind(source)
        .fetch_all(&db.postgres)
        .await?
        .into_iter()
        .collect();
        let contract = self.ctx.declaration.contract.as_deref();
        if contract.is_some() {
            // Fee money arrives outside the token's events, so reread accounts holding tokens.
            wanted.extend(self.ctx.operating.iter().cloned());
            let empty: HashSet<String> = sqlx::query_scalar(
                "SELECT address FROM chain_accounts WHERE source_id = $1 AND balance = 0",
            )
            .bind(source)
            .fetch_all(&db.postgres)
            .await?
            .into_iter()
            .collect();
            wanted.retain(|a| !empty.contains(a) || self.ctx.operating.contains(a));
        } else {
            wanted.retain(|a| !have.contains(a));
        }
        let at = tag(height);
        for address in wanted {
            let native = quantity(&self.rpc.get("eth_getBalance", json!([address, at])).await?)
                .ok_or_else(|| malformed("balance"))?;
            let nonce = quantity(
                &self
                    .rpc
                    .get("eth_getTransactionCount", json!([address, at]))
                    .await?,
            )
            .and_then(|n| i64::try_from(n).ok())
            .ok_or_else(|| malformed("nonce"))?;
            let balance = match contract {
                None => native,
                Some(contract) => {
                    let bytes =
                        evm::parse_address(&address).ok_or(ExchangeError::AddressInvalid)?;
                    let data = format!("0x70a08231{}", hex::encode(evm::word(&bytes)));
                    quantity(&self.eth_call(contract, &data, &at).await?)
                        .ok_or_else(|| malformed("token balance"))?
                }
            };
            sqlx::query(
                "INSERT INTO chain_accounts (source_id, address, balance, gas_balance, nonce, height)
                 VALUES ($1, $2, $3::numeric, $4::numeric, $5, $6)
                 ON CONFLICT (source_id, address) DO UPDATE SET balance = EXCLUDED.balance,
                   gas_balance = EXCLUDED.gas_balance, nonce = EXCLUDED.nonce, height = EXCLUDED.height",
            )
            .bind(source)
            .bind(&address)
            .bind(balance.to_string())
            .bind(native.to_string())
            .bind(nonce)
            .bind(height)
            .execute(&db.postgres)
            .await?;
        }
        Ok(())
    }
}

pub async fn known(rpc: &Rpc, hash: &str) -> Result<bool> {
    Ok(!rpc
        .get("eth_getTransactionByHash", json!([hash]))
        .await?
        .is_null())
}

pub async fn send(rpc: &Rpc, tx: &SignedTx) -> Result<()> {
    let built = evm::Tx::build(&tx.envelope).ok_or_else(|| malformed("stored transaction"))?;
    // Refuse to send what would revert.
    let estimate = rpc
        .get(
            "eth_estimateGas",
            json!([{
                "from": tx.envelope.from,
                "to": format!("0x{}", hex::encode(built.to)),
                "value": format!("0x{:x}", built.value),
                "data": format!("0x{}", hex::encode(&built.data)),
            }]),
        )
        .await?;
    if quantity(&estimate).is_none_or(|gas| gas > u128::from(built.gas_limit)) {
        return Err(ExchangeError::Internal(format!(
            "{} needs more gas than its limit",
            tx.tx_hash
        )));
    }
    let sent = rpc
        .get(
            "eth_sendRawTransaction",
            json!([format!("0x{}", hex::encode(&tx.raw))]),
        )
        .await?;
    if sent.as_str().map(str::to_ascii_lowercase).as_deref() != Some(tx.tx_hash.as_str()) {
        return Err(malformed("hash of sent transaction"));
    }
    Ok(())
}

/// The nonce of `tx` was used by another transaction at final depth.
pub async fn conflicted(rpc: &Rpc, tx: &SignedTx, depth: i64) -> Result<bool> {
    let Funding::Evm { nonce } = tx.envelope.funding else {
        return Ok(false);
    };
    let tip = quantity(&rpc.get("eth_blockNumber", json!([])).await?)
        .ok_or_else(|| malformed("block number"))? as i64;
    let at = tip - depth + 1;
    if at < 0 {
        return Ok(false);
    }
    let used = quantity(
        &rpc.get(
            "eth_getTransactionCount",
            json!([tx.envelope.from, tag(at as i32)]),
        )
        .await?,
    )
    .ok_or_else(|| malformed("nonce"))?;
    Ok(used > u128::from(nonce) && !known(rpc, &tx.tx_hash).await?)
}
