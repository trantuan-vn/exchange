//! One `custodyd` pass per asset (spec C 6.3): import, deposits, routing, broadcast of signed
//! bodies, finalization, reorg of withdrawals, then reconciliation. This pass never signs.

use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::chain::{self, ChainBroadcast, ChainSource, SpendState};
use super::deposits;
use super::policy::{self, AssetPolicy};
use super::recon::{self, ChainRecon};
use super::withdrawals::{self, Withdrawal};
use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::errors::Result;

/// Every asset with a policy in effect on this venue. Returns one reconciliation per asset.
pub async fn tick<C: ChainSource + ChainBroadcast>(db: &Db, chain: &C) -> Result<Vec<ChainRecon>> {
    let mut results = Vec::new();
    for token in policy::policy_tokens(db, crate::venue::id()).await? {
        if let Some(recon) = tick_token(db, chain, &token).await? {
            results.push(recon);
        }
    }
    Ok(results)
}

/// Every asset on the chain its own policy declares. A failure on one asset does not stop the
/// others. Real chains are read only once custody of the asset is open.
pub async fn tick_declared(db: &Db) -> Result<Vec<ChainRecon>> {
    let venue = crate::venue::id();
    let mut results = Vec::new();
    for token in policy::policy_tokens(db, venue).await? {
        let pass = async {
            let Some(policy) = policy::effective_policy(&db.postgres, venue, &token).await? else {
                return Ok(None);
            };
            if policy.network != "sim"
                && policy::controls(&db.postgres, venue, &token)
                    .await?
                    .is_none()
            {
                return Ok(None);
            }
            let chain = super::adapter::DeclaredChain::for_policy(&policy)?;
            tick_token(db, &chain, &token).await
        };
        match pass.await {
            Ok(Some(recon)) => results.push(recon),
            Ok(None) => {}
            Err(error) => log::error!("custody tick of {token} failed: {error}"),
        }
    }
    Ok(results)
}

/// Hash of a signed body once the network has it. `None` when this one send failed on a chain
/// that lets the rest of the pass go on.
async fn deliver<C: ChainBroadcast>(
    db: &Db,
    chain: &C,
    token: &str,
    id: Uuid,
    body: &[u8],
) -> Result<Option<String>> {
    let sent = async {
        let hash = chain.signed_hash(db, token, id, body).await?;
        if !chain.seen(db, token, &hash).await? {
            chain.broadcast(db, token, body).await?;
        }
        Ok::<_, crate::errors::ExchangeError>(hash)
    };
    match sent.await {
        Ok(hash) => Ok(Some(hash)),
        Err(error) if chain.isolates_failures() => {
            log::warn!("{token}: broadcast of {id} failed: {error}");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

pub async fn tick_token<C: ChainSource + ChainBroadcast>(
    db: &Db,
    chain: &C,
    token: &str,
) -> Result<Option<ChainRecon>> {
    let Some(policy) = policy::effective_policy(&db.postgres, crate::venue::id(), token).await?
    else {
        return Ok(None);
    };
    chain.import(db, token).await?;
    deposits::process(db, &policy).await?;
    withdrawals::advance(db, &policy).await?;
    broadcast_signed(db, chain, &policy).await?;
    broadcast_wallet_transfers(db, chain, &policy).await?;
    settle_withdrawals(db, chain, &policy).await?;
    Ok(Some(recon::reconcile(db, &policy).await?))
}

async fn lock(tx: &mut Transaction<'_, Postgres>, id: Uuid) -> Result<Option<Withdrawal>> {
    let row = sqlx::query(
        r#"
        SELECT w.id, w.command_id, w.account_id, w.token_ticker, w.amount::TEXT AS amount, w.destination,
               w.status::TEXT AS status, w.tier::TEXT AS tier, w.created_at,
               (SELECT a.tx_hash FROM withdrawal_attempts a WHERE a.withdrawal_id = w.id AND a.tx_hash IS NOT NULL
                ORDER BY a.nonce DESC LIMIT 1) AS tx_hash
        FROM withdrawal_requests w WHERE w.id = $1 FOR UPDATE OF w
        "#,
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|row| {
        Ok(Withdrawal {
            id: row.try_get("id")?,
            command_id: row.try_get("command_id")?,
            account_id: row.try_get("account_id")?,
            token_ticker: row.try_get("token_ticker")?,
            amount: super::atoms(&row, "amount")?,
            destination: row.try_get("destination")?,
            status: row.try_get("status")?,
            tier: row.try_get("tier")?,
            tx_hash: row.try_get("tx_hash")?,
            created_at: row.try_get("created_at")?,
        })
    })
    .transpose()
}

/// Send each signed attempt once. If the network already has the hash (a crash after sending and
/// before commit), only the bookkeeping is finished; no second body is sent.
async fn broadcast_signed<C: ChainBroadcast>(
    db: &Db,
    chain: &C,
    policy: &AssetPolicy,
) -> Result<()> {
    let token = policy.token_ticker.as_str();
    let open = policy::controls(&db.postgres, crate::venue::id(), token)
        .await?
        .is_some_and(|controls| controls.withdrawals_enabled);
    if !open {
        return Ok(());
    }
    let rows = sqlx::query(
        r#"
        SELECT w.id AS withdrawal_id, a.id AS attempt_id, a.tx_body
        FROM withdrawal_requests w
        JOIN withdrawal_attempts a ON a.withdrawal_id = w.id
        JOIN withdrawal_signatures s ON s.attempt_id = a.id
        WHERE w.venue_id = $1 AND w.token_ticker = $2 AND w.status = 'signed' AND a.tx_hash IS NULL
        ORDER BY w.created_at
        "#,
    )
    .bind(crate::venue::id())
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    for row in rows {
        let withdrawal_id: Uuid = row.try_get("withdrawal_id")?;
        let attempt_id: Uuid = row.try_get("attempt_id")?;
        let body: Vec<u8> = row.try_get("tx_body")?;
        let Some(hash) = deliver(db, chain, token, attempt_id, &body).await? else {
            continue;
        };
        let mut tx = db.begin_transaction().await?;
        let Some(mut request) = lock(&mut tx, withdrawal_id).await? else {
            continue;
        };
        if request.status != "signed" {
            continue;
        }
        sqlx::query(
            "UPDATE withdrawal_attempts SET tx_hash = $2 WHERE id = $1 AND tx_hash IS NULL",
        )
        .bind(attempt_id)
        .bind(&hash)
        .execute(&mut *tx)
        .await?;
        db.post_ledger(
            &mut tx,
            Uuid::new_v4(),
            Uuid::new_v4(),
            "withdrawal_broadcast",
            &[
                LedgerLine::debit(
                    LedgerAccount::ClientLocked,
                    Some(request.account_id),
                    token,
                    request.amount,
                )
                .with_withdrawal(request.id),
                LedgerLine::credit(
                    LedgerAccount::WithdrawalBroadcast,
                    Some(request.account_id),
                    token,
                    request.amount,
                )
                .with_withdrawal(request.id),
            ],
        )
        .await?;
        request.tx_hash = Some(hash);
        withdrawals::set_status(&mut tx, &mut request, "broadcast", None).await?;
        tx.commit().await?;
    }
    Ok(())
}

async fn broadcast_wallet_transfers<C: ChainBroadcast>(
    db: &Db,
    chain: &C,
    policy: &AssetPolicy,
) -> Result<()> {
    let token = policy.token_ticker.as_str();
    let rows = sqlx::query(
        "SELECT id, tx_body FROM wallet_transfers
         WHERE venue_id = $1 AND token_ticker = $2 AND tx_body IS NOT NULL AND tx_hash IS NULL ORDER BY created_at",
    )
    .bind(crate::venue::id())
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let body: Vec<u8> = row.try_get("tx_body")?;
        let Some(hash) = deliver(db, chain, token, id, &body).await? else {
            continue;
        };
        sqlx::query("UPDATE wallet_transfers SET tx_hash = $2 WHERE id = $1 AND tx_hash IS NULL")
            .bind(id)
            .bind(&hash)
            .execute(&db.postgres)
            .await?;
    }
    Ok(())
}

/// `broadcast` to `final` at final depth, to `dead` when gone. A `final` whose transaction every
/// source dropped is reversed, goes `dead`, and closes withdrawals of the asset.
async fn settle_withdrawals<C: ChainBroadcast>(
    db: &Db,
    chain: &C,
    policy: &AssetPolicy,
) -> Result<()> {
    let token = policy.token_ticker.as_str();
    let spends = chain::spends(&db.postgres, crate::venue::id(), token).await?;
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM withdrawal_requests
         WHERE venue_id = $1 AND token_ticker = $2 AND status IN ('broadcast', 'final') ORDER BY created_at",
    )
    .bind(crate::venue::id())
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    for id in ids {
        let mut tx = db.begin_transaction().await?;
        let Some(mut request) = lock(&mut tx, id).await? else {
            continue;
        };
        let Some(hash) = request.tx_hash.clone() else {
            continue;
        };
        let state = chain::spend_state(
            &spends,
            &hash,
            policy.min_sources,
            policy.confirmations_final,
        );
        let owner = Some(request.account_id);
        let amount = request.amount;
        let line = |account: LedgerAccount, debit: bool, owner: Option<Uuid>, amount: u128| {
            let line = if debit {
                LedgerLine::debit(account, owner, token, amount)
            } else {
                LedgerLine::credit(account, owner, token, amount)
            };
            line.with_withdrawal(id)
        };
        match (request.status.as_str(), state) {
            ("broadcast", SpendState::Final { amount: spent }) => {
                let gas = spent.saturating_sub(amount);
                let mut lines = vec![
                    line(LedgerAccount::WithdrawalBroadcast, true, owner, amount),
                    line(LedgerAccount::ClientCustody, false, None, amount),
                ];
                if gas > 0 {
                    lines.push(
                        line(LedgerAccount::NetworkFee, true, None, gas).with_code("network_fee"),
                    );
                    lines.push(
                        line(LedgerAccount::ClientCustody, false, None, gas)
                            .with_code("network_fee"),
                    );
                }
                db.post_ledger(
                    &mut tx,
                    Uuid::new_v4(),
                    Uuid::new_v4(),
                    "withdrawal_final",
                    &lines,
                )
                .await?;
                withdrawals::set_status(&mut tx, &mut request, "final", None).await?;
            }
            ("broadcast", SpendState::Absent) if !chain.pending(db, token, &hash).await? => {
                db.post_ledger(
                    &mut tx,
                    Uuid::new_v4(),
                    Uuid::new_v4(),
                    "withdrawal_dead",
                    &[
                        line(LedgerAccount::WithdrawalBroadcast, true, owner, amount),
                        line(LedgerAccount::ClientLocked, false, owner, amount),
                    ],
                )
                .await?;
                withdrawals::set_status(&mut tx, &mut request, "dead", None).await?;
            }
            ("final", SpendState::Absent) if !chain.pending(db, token, &hash).await? => {
                let gas = final_gas(&mut tx, id).await?;
                let mut lines = vec![
                    line(LedgerAccount::ClientCustody, true, None, amount),
                    line(LedgerAccount::WithdrawalBroadcast, false, owner, amount),
                ];
                if gas > 0 {
                    lines.push(
                        line(LedgerAccount::ClientCustody, true, None, gas)
                            .with_code("network_fee_reverse"),
                    );
                    lines.push(
                        line(LedgerAccount::NetworkFee, false, None, gas)
                            .with_code("network_fee_reverse"),
                    );
                }
                db.post_ledger(
                    &mut tx,
                    Uuid::new_v4(),
                    Uuid::new_v4(),
                    "withdrawal_final_reverse",
                    &lines,
                )
                .await?;
                db.post_ledger(
                    &mut tx,
                    Uuid::new_v4(),
                    Uuid::new_v4(),
                    "withdrawal_dead",
                    &[
                        line(LedgerAccount::WithdrawalBroadcast, true, owner, amount),
                        line(LedgerAccount::ClientLocked, false, owner, amount),
                    ],
                )
                .await?;
                withdrawals::set_status(&mut tx, &mut request, "dead", None).await?;
                policy::record_halt(&mut tx, token, false, "withdrawal_reorg").await?;
            }
            _ => {}
        }
        tx.commit().await?;
    }
    Ok(())
}

/// Network fee booked by the last `withdrawal_final` of the request, net of earlier reversals.
async fn final_gas(tx: &mut Transaction<'_, Postgres>, withdrawal_id: Uuid) -> Result<u128> {
    let net: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(debit - credit), 0)::TEXT FROM ledger_entries WHERE withdrawal_id = $1 AND account = 'network_fee'",
    )
    .bind(withdrawal_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(net
        .parse::<i128>()
        .map(|value| u128::try_from(value.max(0)).unwrap_or(0))
        .unwrap_or(0))
}
