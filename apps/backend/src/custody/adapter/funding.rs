//! Chooses what pays for a transaction, from the view `custodyd` stored. The signer calls no node.

use std::collections::{BTreeMap, HashMap, HashSet};

use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::envelope::{Envelope, Funding, Input};
use super::scan::{signed_from_row, SignedTx, SIGNED_COLUMNS};
use super::{bitcoin, Declaration, Family};
use crate::custody::policy::AssetPolicy;
use crate::errors::{ExchangeError, Result};

pub struct Intent<'a> {
    pub id: Uuid,
    pub subject_id: Uuid,
    /// Preferred source. For a wallet transfer, the only source.
    pub from: &'a str,
    pub to: &'a str,
    pub amount: u128,
    pub internal: bool,
}

fn short(token: &str) -> ExchangeError {
    log::warn!("no spendable funds on chain cover a {token} transfer yet");
    ExchangeError::CustodyIncomplete
}

struct Held {
    address: String,
    path: String,
}

pub async fn build(
    tx: &mut Transaction<'_, Postgres>,
    policy: &AssetPolicy,
    declaration: &Declaration,
    intent: &Intent<'_>,
) -> Result<Envelope> {
    let venue = crate::venue::id();
    let token = policy.token_ticker.as_str();
    // One builder per token, so two transactions never take the same funds.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("chain_funding:{venue}:{token}"))
        .execute(&mut **tx)
        .await?;

    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT address, key_path, tier::TEXT FROM custody_addresses
         WHERE venue_id = $1 AND token_ticker = $2 AND key_path IS NOT NULL AND book = 'client'",
    )
    .bind(venue)
    .bind(token)
    .fetch_all(&mut **tx)
    .await?;
    let all: HashMap<&str, (&str, &str)> = rows
        .iter()
        .map(|(a, p, t)| (a.as_str(), (p.as_str(), t.as_str())))
        .collect();
    let (from_path, tier) = *all
        .get(intent.from)
        .ok_or(ExchangeError::CustodyIncomplete)?;
    let to_path = if intent.internal {
        Some(
            all.get(intent.to)
                .ok_or(ExchangeError::AddressInvalid)?
                .0
                .to_string(),
        )
    } else {
        None
    };
    let pool: HashMap<String, Held> = rows
        .iter()
        .filter(|(a, _, t)| a == intent.from || (!intent.internal && t == tier))
        .map(|(a, p, _)| {
            (
                a.clone(),
                Held {
                    address: a.clone(),
                    path: p.clone(),
                },
            )
        })
        .collect();

    let signed: Vec<SignedTx> = sqlx::query(&format!(
        "SELECT {SIGNED_COLUMNS} FROM chain_signed_txs WHERE venue_id = $1 AND token_ticker = $2 ORDER BY created_at"
    ))
    .bind(venue)
    .bind(token)
    .fetch_all(&mut **tx)
    .await?
    .iter()
    .map(signed_from_row)
    .collect::<Result<_>>()?;

    let sources: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM chain_sources WHERE venue_id = $1 AND token_ticker = $2 ORDER BY name",
    )
    .bind(venue)
    .bind(token)
    .fetch_all(&mut **tx)
    .await?;
    if sources.len() < policy.min_sources {
        return Err(ExchangeError::CustodyIncomplete);
    }

    let mut envelope = Envelope {
        network: declaration.family.as_str().to_string(),
        network_id: declaration.network_id.clone(),
        contract: declaration.contract.clone(),
        id: intent.id,
        from: intent.from.to_string(),
        from_path: from_path.to_string(),
        to: intent.to.to_string(),
        to_path,
        amount: intent.amount,
        fee: policy.gas_atoms,
        funding: Funding::Evm { nonce: 0 },
    };
    match declaration.family {
        Family::Bitcoin => {
            let inputs = bitcoin_inputs(tx, policy, &sources, &pool, &signed, intent).await?;
            envelope.funding = Funding::Bitcoin { inputs };
        }
        Family::Evm => {
            let (held, nonce) =
                evm_account(tx, policy, declaration, &sources, &pool, &signed, intent).await?;
            envelope.from = held.address.clone();
            envelope.from_path = held.path.clone();
            envelope.funding = Funding::Evm { nonce };
        }
        _ => return Err(ExchangeError::CustodyIncomplete),
    }
    Ok(envelope)
}

async fn bitcoin_inputs(
    tx: &mut Transaction<'_, Postgres>,
    policy: &AssetPolicy,
    sources: &[Uuid],
    pool: &HashMap<String, Held>,
    signed: &[SignedTx],
    intent: &Intent<'_>,
) -> Result<Vec<Input>> {
    let token = policy.token_ticker.as_str();
    let amount = u64::try_from(intent.amount).map_err(|_| ExchangeError::InvalidAmount)?;
    let fee = u64::try_from(policy.gas_atoms).map_err(|_| ExchangeError::InvalidAmount)?;
    if amount < bitcoin::DUST {
        return Err(ExchangeError::InvalidAmount);
    }
    let need = amount
        .checked_add(fee)
        .ok_or(ExchangeError::InvalidAmount)?;

    let mut reserved = HashSet::new();
    let mut own = HashSet::new();
    let mut earlier = HashSet::new();
    for done in signed {
        own.insert(done.tx_hash.as_str());
        if let Funding::Bitcoin { inputs } = &done.envelope.funding {
            for input in inputs {
                let key = (input.txid.clone(), input.vout);
                if done.subject_id == intent.subject_id {
                    earlier.insert(key.clone());
                }
                reserved.insert(key);
            }
        }
    }

    // Unspent on every source, and either credited to someone or produced by our own spend.
    let rows = sqlx::query(
        "SELECT u.tx_hash, u.output_index, MIN(u.address) AS address, MIN(u.value)::TEXT AS value,
                EXISTS (SELECT 1 FROM chain_transfers t WHERE t.venue_id = $2 AND t.token_ticker = $3
                        AND t.tx_hash = u.tx_hash AND t.output_index = u.output_index AND t.status = 'credited') AS credited
         FROM chain_utxos u JOIN chain_scan_cursors c ON c.source_id = u.source_id
         WHERE u.source_id = ANY($1) AND u.spent_by IS NULL
           AND (NOT u.coinbase OR c.height - u.block_height >= 100)
         GROUP BY u.tx_hash, u.output_index
         HAVING COUNT(*) = $4 AND COUNT(DISTINCT u.value) = 1 AND COUNT(DISTINCT u.address) = 1",
    )
    .bind(sources)
    .bind(crate::venue::id())
    .bind(token)
    .bind(sources.len() as i64)
    .fetch_all(&mut **tx)
    .await?;

    let mut free = Vec::new();
    let mut pinned = Vec::new();
    for row in rows {
        let txid: String = row.try_get("tx_hash")?;
        let vout = row.try_get::<i32, _>("output_index")? as u32;
        let address: String = row.try_get("address")?;
        let value = u64::try_from(crate::custody::atoms(&row, "value")?)
            .map_err(|_| ExchangeError::InvalidAmount)?;
        let Some(held) = pool.get(&address) else {
            continue;
        };
        if !row.try_get::<bool, _>("credited")? && !own.contains(txid.as_str()) {
            continue;
        }
        let key = (txid.clone(), vout);
        let input = Input {
            txid,
            vout,
            value,
            path: held.path.clone(),
        };
        if earlier.contains(&key) {
            pinned.push(input);
        } else if !reserved.contains(&key) {
            free.push(input);
        }
    }
    // A new attempt of the same withdrawal reuses an earlier input, so only one can confirm.
    pinned.extend(select(free, need, &pinned).ok_or_else(|| short(token))?);
    if fee < bitcoin::vsize(pinned.len()) {
        log::warn!(
            "{token}: gas_atoms is below 1 sat/vB for {} inputs",
            pinned.len()
        );
        return Err(ExchangeError::CustodyIncomplete);
    }
    Ok(pinned)
}

/// Largest first. Change is either zero or large enough to relay.
fn select(mut free: Vec<Input>, need: u64, pinned: &[Input]) -> Option<Vec<Input>> {
    let fits = |total: u64| total == need || total >= need + bitcoin::DUST;
    free.sort_by(|a, b| b.value.cmp(&a.value).then(a.txid.cmp(&b.txid)));
    let mut total: u64 = pinned.iter().map(|i| i.value).sum();
    let mut chosen = Vec::new();
    if pinned.is_empty() {
        if let Some(one) = free.iter().rev().find(|i| fits(i.value)) {
            return Some(vec![one.clone()]);
        }
    }
    let mut skipped = Vec::new();
    for input in free {
        if fits(total) {
            break;
        }
        if pinned.len() + chosen.len() >= bitcoin::MAX_INPUTS {
            return None;
        }
        let next = total + input.value;
        if next > need && !fits(next) {
            skipped.push(input);
            continue;
        }
        total = next;
        chosen.push(input);
    }
    if !fits(total) {
        for input in skipped {
            total += input.value;
            chosen.push(input);
            if fits(total) {
                break;
            }
        }
    }
    (fits(total) && pinned.len() + chosen.len() <= bitcoin::MAX_INPUTS).then_some(chosen)
}

async fn evm_account<'p>(
    tx: &mut Transaction<'_, Postgres>,
    policy: &AssetPolicy,
    declaration: &Declaration,
    sources: &[Uuid],
    pool: &'p HashMap<String, Held>,
    signed: &[SignedTx],
    intent: &Intent<'_>,
) -> Result<(&'p Held, u64)> {
    let token = policy.token_ticker.as_str();
    let contract = declaration.contract.is_some();
    if policy.gas_atoms < u128::from(super::evm::gas_limit(contract)) {
        return Err(ExchangeError::CustodyIncomplete);
    }
    let rows = sqlx::query(
        "SELECT address, MIN(balance)::TEXT AS balance, MIN(gas_balance)::TEXT AS gas, MAX(nonce) AS nonce
         FROM chain_accounts WHERE source_id = ANY($1) GROUP BY address HAVING COUNT(*) = $2",
    )
    .bind(sources)
    .bind(sources.len() as i64)
    .fetch_all(&mut **tx)
    .await?;
    // Funds seen but not credited stay where they are.
    let held_back: HashMap<String, String> = sqlx::query_as(
        "SELECT address, SUM(amount)::TEXT FROM chain_transfers
         WHERE venue_id = $1 AND token_ticker = $2 AND status IN ('review', 'seen', 'held') GROUP BY address",
    )
    .bind(crate::venue::id())
    .bind(token)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();

    let mut accounts = BTreeMap::new();
    for row in rows {
        accounts.insert(
            row.try_get::<String, _>("address")?,
            (
                crate::custody::atoms(&row, "balance")?,
                crate::custody::atoms(&row, "gas")?,
                row.try_get::<i64, _>("nonce")? as u64,
            ),
        );
    }
    let nonce_of = |done: &SignedTx| match done.envelope.funding {
        Funding::Evm { nonce } => Some(nonce),
        _ => None,
    };
    let previous = signed
        .iter()
        .rev()
        .find(|done| done.subject_id == intent.subject_id);

    // Keep the earlier slot while it is open, so only one attempt can confirm.
    if let Some((prev, n)) = previous.and_then(|p| Some((p, nonce_of(p)?))) {
        let from = &prev.envelope.from;
        if accounts
            .get(from)
            .is_some_and(|(_, _, chain_nonce)| n >= *chain_nonce)
        {
            return pool
                .get(from)
                .map(|held| (held, n))
                .ok_or_else(|| short(token));
        }
    }

    let mut candidates: Vec<(&Held, u128, u64)> = Vec::new();
    for (address, (balance, gas, chain_nonce)) in &accounts {
        let Some(held) = pool.get(address) else {
            continue;
        };
        let mut nonce = *chain_nonce;
        let mut balance = balance.saturating_sub(
            held_back
                .get(address)
                .and_then(|v| v.parse::<u128>().ok())
                .unwrap_or(0),
        );
        let mut gas = *gas;
        let mut used = HashSet::new();
        for done in signed.iter().filter(|d| &d.envelope.from == address) {
            let Some(n) = nonce_of(done) else { continue };
            if n >= *chain_nonce && used.insert(n) {
                balance = balance.saturating_sub(done.envelope.amount);
                gas = gas.saturating_sub(done.envelope.fee);
                nonce = nonce.max(n + 1);
            }
        }
        let enough = if contract {
            balance >= intent.amount && gas >= policy.gas_atoms
        } else {
            balance >= intent.amount.saturating_add(policy.gas_atoms)
        };
        if enough {
            candidates.push((held, balance, nonce));
        }
    }
    candidates
        .into_iter()
        .max_by_key(|(held, balance, _)| (held.address == intent.from, *balance))
        .map(|(held, _, nonce)| (held, nonce))
        .ok_or_else(|| short(token))
}
