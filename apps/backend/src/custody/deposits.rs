//! Chain deposits (spec C 5.2 and 7). Every output to a custody address that the sources agree
//! on goes through `suspense` first; only an approved owner with credits open gets `deposit_credit`.

use std::collections::HashSet;

use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::addresses::{self, CustodyAddress};
use super::chain::{self, Agreement};
use super::notify;
use super::policy::{self, AssetPolicy};
use crate::db::ledger::{lock_balance_projection, LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};

pub const REORG_REASON: &str = "deposit_reorg_shortfall";

#[derive(Debug, Clone)]
struct TransferRow {
    id: Uuid,
    account_id: Option<Uuid>,
    amount: u128,
    status: String,
    hold_reason: Option<String>,
}

impl TransferRow {
    /// Owner of the `suspense` lines: the address owner unless the output is held.
    fn suspense_owner(&self) -> Option<Uuid> {
        if self.hold_reason.is_some() {
            None
        } else {
            self.account_id
        }
    }
}

/// Net postings of one transfer, read from the ledger rather than from its status.
#[derive(Debug, Default)]
struct Posted {
    /// Debit minus credit on `client_custody`.
    custody: i128,
    /// Credit minus debit on `suspense`.
    suspense: i128,
    /// A `deposit_credit` line exists.
    credited: bool,
    /// `client_available` taken back by `deposit_reverse`, minus what `deposit_restore` returned.
    taken: i128,
    /// Debit minus credit on `shortfall`.
    short: i128,
    /// Credit minus debit on `operating_float`.
    float: i128,
}

async fn posted(tx: &mut Transaction<'_, Postgres>, transfer_id: Uuid) -> Result<Posted> {
    let rows = sqlx::query(
        r#"
        SELECT account::TEXT AS account, business_code,
               SUM(debit)::TEXT AS debit, SUM(credit)::TEXT AS credit
        FROM ledger_entries
        WHERE chain_transfer_id = $1
        GROUP BY account, business_code
        "#,
    )
    .bind(transfer_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut posted = Posted::default();
    for row in rows {
        let account: String = row.try_get("account")?;
        let code: String = row.try_get("business_code")?;
        let debit = super::signed_atoms(&row, "debit")?;
        let credit = super::signed_atoms(&row, "credit")?;
        match account.as_str() {
            "client_custody" | "house_custody" => posted.custody += debit - credit,
            "suspense" => posted.suspense += credit - debit,
            "shortfall" => posted.short += debit - credit,
            "operating_float" => posted.float += credit - debit,
            "house" if code == "house_credit" => posted.credited = true,
            "client_available" => {
                if code == "deposit_credit" {
                    posted.credited = true;
                }
                if code == "deposit_reverse" {
                    posted.taken += debit;
                }
                if code == "deposit_restore" {
                    posted.taken -= credit;
                }
            }
            _ => {}
        }
    }
    Ok(posted)
}

/// Hashes the venue itself sent. Their outputs to custody addresses are moves, not deposits.
async fn outgoing_hashes(db: &Db, venue_id: &str, token: &str) -> Result<HashSet<String>> {
    let hashes: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT tx_hash FROM wallet_transfers
        WHERE venue_id = $1 AND token_ticker = $2 AND tx_hash IS NOT NULL
        UNION
        SELECT a.tx_hash FROM withdrawal_attempts a
        JOIN withdrawal_requests w ON w.id = a.withdrawal_id
        WHERE w.venue_id = $1 AND w.token_ticker = $2 AND a.tx_hash IS NOT NULL
        UNION
        SELECT tx_hash FROM chain_signed_txs WHERE venue_id = $1 AND token_ticker = $2
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    Ok(hashes.into_iter().collect())
}

/// One pass over every observed output of the asset.
pub async fn process(db: &Db, policy: &AssetPolicy) -> Result<()> {
    let venue_id = crate::venue::id();
    let token = policy.token_ticker.as_str();
    let observations = chain::observations(&db.postgres, venue_id, token).await?;
    let custody = addresses::custody_addresses(&db.postgres, venue_id, token).await?;
    let own = outgoing_hashes(db, venue_id, token).await?;
    for ((tx_hash, output_index), reports) in chain::by_output(&observations) {
        if own.contains(&tx_hash) {
            continue;
        }
        let Some(address) = reports
            .iter()
            .find_map(|report| custody.get(&report.address))
        else {
            continue;
        };
        let agreement = chain::agreement(&reports, policy.min_sources);
        let reported = reports
            .iter()
            .find(|report| report.address == address.address)
            .map(|report| (report.amount, report.memo.clone()))
            .unwrap_or((reports[0].amount, reports[0].memo.clone()));
        process_output(
            db,
            policy,
            &tx_hash,
            output_index,
            address,
            &agreement,
            reported,
        )
        .await?;
    }
    Ok(())
}

/// `(account_id, hold_reason)` of a new output to `address`.
fn classify(
    policy: &AssetPolicy,
    address: &CustodyAddress,
    memo: Option<&str>,
    amount: u128,
) -> (Option<Uuid>, Option<String>) {
    if address.book == "house" || address.tier == "treasury" {
        return (None, None);
    }
    let Some(owner) = address.account_id else {
        return (None, Some("unknown_address".to_string()));
    };
    if policy.requires_memo && memo != address.memo.as_deref() {
        return (Some(owner), Some("memo".to_string()));
    }
    if amount < policy.dust_atoms {
        return (Some(owner), Some("dust".to_string()));
    }
    (Some(owner), None)
}

async fn set_status(
    tx: &mut Transaction<'_, Postgres>,
    row: &mut TransferRow,
    token: &str,
    status: &str,
    tx_hash: &str,
) -> Result<()> {
    if row.status == status {
        return Ok(());
    }
    sqlx::query("UPDATE chain_transfers SET status = $2::chain_transfer_status WHERE id = $1")
        .bind(row.id)
        .bind(status)
        .execute(&mut **tx)
        .await?;
    row.status = status.to_string();
    if let Some(account_id) = row.account_id {
        notify::notify(
            tx,
            account_id,
            notify::event("deposit", row.id, token, row.amount, status, Some(tx_hash)),
        )
        .await?;
    }
    Ok(())
}

async fn post(
    db: &Db,
    tx: &mut Transaction<'_, Postgres>,
    code: &str,
    lines: &[LedgerLine],
) -> Result<()> {
    let lines: Vec<LedgerLine> = lines
        .iter()
        .filter(|line| line.debit > 0 || line.credit > 0)
        .cloned()
        .collect();
    if lines.is_empty() {
        return Ok(());
    }
    db.post_ledger(tx, Uuid::new_v4(), Uuid::new_v4(), code, &lines)
        .await
}

async fn process_output(
    db: &Db,
    policy: &AssetPolicy,
    tx_hash: &str,
    output_index: i32,
    address: &CustodyAddress,
    agreement: &Agreement,
    reported: (u128, Option<String>),
) -> Result<()> {
    let venue_id = crate::venue::id();
    let token = policy.token_ticker.as_str();
    let mut forgotten = None;
    let mut tx = db.begin_transaction().await?;
    let existing = sqlx::query(
        r#"
        SELECT id, account_id, amount::TEXT AS amount, status::TEXT AS status, hold_reason
        FROM chain_transfers
        WHERE venue_id = $1 AND tx_hash = $2 AND output_index = $3
        FOR UPDATE
        "#,
    )
    .bind(venue_id)
    .bind(tx_hash)
    .bind(output_index)
    .fetch_optional(&mut *tx)
    .await?;
    let mut row = match existing {
        Some(row) => Some(TransferRow {
            id: row.try_get("id")?,
            account_id: row.try_get("account_id")?,
            amount: super::atoms(&row, "amount")?,
            status: row.try_get("status")?,
            hold_reason: row.try_get("hold_reason")?,
        }),
        None => None,
    };

    match agreement {
        Agreement::Single => {}
        Agreement::Disagree => match row.as_mut() {
            None => {
                let (account_id, hold_reason) =
                    classify(policy, address, reported.1.as_deref(), reported.0);
                insert(
                    &mut tx,
                    venue_id,
                    token,
                    tx_hash,
                    output_index,
                    address,
                    account_id,
                    reported.0,
                    "review",
                    hold_reason,
                )
                .await?;
            }
            Some(row) => {
                if matches!(row.status.as_str(), "seen" | "held") {
                    set_status(&mut tx, row, token, "review", tx_hash).await?;
                }
            }
        },
        Agreement::Gone => {
            if let Some(row) = row.as_mut() {
                if let Some(account_id) = reverse(db, &mut tx, policy, row, tx_hash).await? {
                    forgotten = Some(account_id);
                }
            }
        }
        Agreement::Agreed {
            memo,
            amount,
            confirmations,
            ..
        } => {
            if row.is_none() {
                let (account_id, hold_reason) = classify(policy, address, memo.as_deref(), *amount);
                let inserted = insert(
                    &mut tx,
                    venue_id,
                    token,
                    tx_hash,
                    output_index,
                    address,
                    account_id,
                    *amount,
                    "review",
                    hold_reason,
                )
                .await?;
                row = Some(inserted);
            }
            let row = row.as_mut().expect("transfer row");
            if row.amount != *amount {
                // An output never changes amount under one hash; leave it for review.
                set_status(&mut tx, row, token, "review", tx_hash).await?;
            } else {
                agreed(db, &mut tx, policy, row, address, *confirmations, tx_hash).await?;
            }
        }
    }
    tx.commit().await?;
    if let Some(account_id) = forgotten {
        db.forget_account_sessions(account_id).await;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert(
    tx: &mut Transaction<'_, Postgres>,
    venue_id: &str,
    token: &str,
    tx_hash: &str,
    output_index: i32,
    address: &CustodyAddress,
    account_id: Option<Uuid>,
    amount: u128,
    status: &str,
    hold_reason: Option<String>,
) -> Result<TransferRow> {
    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO chain_transfers (venue_id, token_ticker, tx_hash, output_index, account_id, address, amount, status, hold_reason)
        VALUES ($1, $2, $3, $4, $5, $6, $7::numeric, $8::chain_transfer_status, $9)
        RETURNING id
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .bind(tx_hash)
    .bind(output_index)
    .bind(account_id)
    .bind(&address.address)
    .bind(amount.to_string())
    .bind(status)
    .bind(&hold_reason)
    .fetch_one(&mut **tx)
    .await?;
    let row = TransferRow {
        id,
        account_id,
        amount,
        status: status.to_string(),
        hold_reason,
    };
    if let Some(account_id) = account_id {
        notify::notify(
            tx,
            account_id,
            notify::event("deposit", id, token, amount, status, Some(tx_hash)),
        )
        .await?;
    }
    Ok(row)
}

/// The sources agree on the output.
async fn agreed(
    db: &Db,
    tx: &mut Transaction<'_, Postgres>,
    policy: &AssetPolicy,
    row: &mut TransferRow,
    address: &CustodyAddress,
    confirmations: i64,
    tx_hash: &str,
) -> Result<()> {
    let token = policy.token_ticker.as_str();
    let posted = posted(tx, row.id).await?;
    let treasury = address.tier == "treasury";
    if address.book == "house" {
        if posted.custody == 0 && !posted.credited {
            post(
                db,
                tx,
                "house_seen",
                &[
                    LedgerLine::debit(LedgerAccount::HouseCustody, None, token, row.amount)
                        .with_chain_transfer(row.id),
                    LedgerLine::credit(LedgerAccount::Suspense, None, token, row.amount)
                        .with_chain_transfer(row.id),
                ],
            )
            .await?;
            if confirmations >= policy.confirmations_credit {
                let house_id: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM accounts WHERE venue_id = $1 AND kind = 'house'",
                )
                .bind(crate::venue::id())
                .fetch_optional(&mut **tx)
                .await?;
                if let Some(owner) = house_id {
                    post(
                        db,
                        tx,
                        "house_credit",
                        &[
                            LedgerLine::debit(LedgerAccount::Suspense, None, token, row.amount)
                                .with_chain_transfer(row.id),
                            LedgerLine::credit(
                                LedgerAccount::House,
                                Some(owner),
                                token,
                                row.amount,
                            )
                            .with_chain_transfer(row.id),
                        ],
                    )
                    .await?;
                    Db::open_deposit_lot_tx(tx, owner, token, row.id, row.amount).await?;
                    set_status(tx, row, token, "credited", tx_hash).await?;
                } else {
                    set_status(tx, row, token, "seen", tx_hash).await?;
                }
            } else {
                set_status(tx, row, token, "seen", tx_hash).await?;
            }
        }
        return Ok(());
    }

    if posted.custody == 0 {
        if posted.credited {
            // Credited, reversed by a reorg, and back on the chain at final depth.
            if confirmations >= policy.confirmations_final {
                restore(db, tx, row, token, &posted).await?;
                set_status(tx, row, token, "credited", tx_hash).await?;
            }
            return Ok(());
        }
        if treasury {
            if confirmations >= policy.confirmations_credit {
                post(
                    db,
                    tx,
                    "treasury_credit",
                    &[
                        LedgerLine::debit(LedgerAccount::ClientCustody, None, token, row.amount)
                            .with_chain_transfer(row.id),
                        LedgerLine::credit(LedgerAccount::OperatingFloat, None, token, row.amount)
                            .with_chain_transfer(row.id),
                    ],
                )
                .await?;
                set_status(tx, row, token, "credited", tx_hash).await?;
            } else {
                set_status(tx, row, token, "seen", tx_hash).await?;
            }
            return Ok(());
        }
        let owner = row.suspense_owner();
        post(
            db,
            tx,
            "deposit_seen",
            &[
                LedgerLine::debit(LedgerAccount::ClientCustody, None, token, row.amount)
                    .with_chain_transfer(row.id),
                LedgerLine::credit(LedgerAccount::Suspense, owner, token, row.amount)
                    .with_chain_transfer(row.id),
            ],
        )
        .await?;
        let status = if row.hold_reason.is_some() {
            "held"
        } else {
            "seen"
        };
        set_status(tx, row, token, status, tx_hash).await?;
    } else if row.status == "review" || row.status == "reversed" {
        let status = if posted.credited || posted.float > 0 {
            "credited"
        } else if row.hold_reason.is_some() {
            "held"
        } else {
            "seen"
        };
        set_status(tx, row, token, status, tx_hash).await?;
    }

    if row.status == "seen"
        && !treasury
        && posted_suspense(tx, row.id).await? > 0
        && confirmations >= policy.confirmations_credit
    {
        try_credit(db, tx, row, token, tx_hash).await?;
    }
    Ok(())
}

async fn posted_suspense(tx: &mut Transaction<'_, Postgres>, transfer_id: Uuid) -> Result<i128> {
    Ok(posted(tx, transfer_id).await?.suspense)
}

/// `deposit_credit` when the owner is approved and credits of the asset are open. Otherwise the
/// deposit stays `seen`, and a later pass credits it once both hold.
async fn try_credit(
    db: &Db,
    tx: &mut Transaction<'_, Postgres>,
    row: &mut TransferRow,
    token: &str,
    tx_hash: &str,
) -> Result<()> {
    let Some(owner) = row.suspense_owner() else {
        return Ok(());
    };
    let open = policy::controls(&mut **tx, crate::venue::id(), token)
        .await?
        .is_some_and(|controls| controls.credits_enabled);
    if !open {
        return Ok(());
    }
    let account = sqlx::query("SELECT a.status::TEXT AS status, p.kind::TEXT AS kind FROM accounts a LEFT JOIN parties p ON p.id = a.party_id WHERE a.id = $1")
        .bind(owner)
        .fetch_one(&mut **tx)
        .await?;
    let status: String = account.try_get("status")?;
    if status != "approved" {
        return Ok(());
    }
    post(
        db,
        tx,
        "deposit_credit",
        &[
            LedgerLine::debit(LedgerAccount::Suspense, Some(owner), token, row.amount)
                .with_chain_transfer(row.id),
            LedgerLine::credit(
                LedgerAccount::ClientAvailable,
                Some(owner),
                token,
                row.amount,
            )
            .with_chain_transfer(row.id),
        ],
    )
    .await?;
    let kind: Option<String> = account.try_get("kind")?;
    if kind.as_deref() == Some("vn_organization") && token != "VND" {
        Db::open_deposit_lot_tx(tx, owner, token, row.id, row.amount).await?;
    }
    set_status(tx, row, token, "credited", tx_hash).await
}

/// Every source dropped the block of this output.
async fn reverse(
    db: &Db,
    tx: &mut Transaction<'_, Postgres>,
    policy: &AssetPolicy,
    row: &mut TransferRow,
    tx_hash: &str,
) -> Result<Option<Uuid>> {
    let token = policy.token_ticker.as_str();
    let posted = posted(tx, row.id).await?;
    if posted.custody <= 0 {
        if row.status == "review" || row.status == "seen" || row.status == "held" {
            set_status(tx, row, token, "reversed", tx_hash).await?;
        }
        return Ok(None);
    }
    let amount = row.amount;
    if posted.float > 0 {
        post(
            db,
            tx,
            "treasury_reverse",
            &[
                LedgerLine::debit(LedgerAccount::OperatingFloat, None, token, amount)
                    .with_chain_transfer(row.id),
                LedgerLine::credit(LedgerAccount::ClientCustody, None, token, amount)
                    .with_chain_transfer(row.id),
            ],
        )
        .await?;
    } else if posted.suspense > 0 {
        post(
            db,
            tx,
            "deposit_reverse",
            &[
                LedgerLine::debit(LedgerAccount::Suspense, row.suspense_owner(), token, amount)
                    .with_chain_transfer(row.id),
                LedgerLine::credit(LedgerAccount::ClientCustody, None, token, amount)
                    .with_chain_transfer(row.id),
            ],
        )
        .await?;
    } else if posted.credited {
        let owner = row
            .account_id
            .ok_or_else(|| ExchangeError::Internal("credited deposit without owner".to_string()))?;
        let balance = lock_balance_projection(tx, owner, token).await?;
        let take = balance.available.min(amount);
        let rest = amount - take;
        post(
            db,
            tx,
            "deposit_reverse",
            &[
                LedgerLine::debit(LedgerAccount::ClientAvailable, Some(owner), token, take)
                    .with_chain_transfer(row.id),
                LedgerLine::credit(LedgerAccount::ClientCustody, None, token, take)
                    .with_chain_transfer(row.id),
                LedgerLine::debit(LedgerAccount::Shortfall, Some(owner), token, rest)
                    .with_chain_transfer(row.id)
                    .with_code("shortfall_open"),
                LedgerLine::credit(LedgerAccount::ClientCustody, None, token, rest)
                    .with_chain_transfer(row.id)
                    .with_code("shortfall_open"),
            ],
        )
        .await?;
        if rest > 0 || balance.locked > 0 {
            restrict(tx, owner).await?;
            set_status(tx, row, token, "reversed", tx_hash).await?;
            return Ok(Some(owner));
        }
    }
    set_status(tx, row, token, "reversed", tx_hash).await?;
    Ok(None)
}

/// `deposit_restore` and `shortfall_close`: give back exactly what the reversal took.
async fn restore(
    db: &Db,
    tx: &mut Transaction<'_, Postgres>,
    row: &TransferRow,
    token: &str,
    posted: &Posted,
) -> Result<()> {
    let owner = row
        .account_id
        .ok_or_else(|| ExchangeError::Internal("credited deposit without owner".to_string()))?;
    let taken = u128::try_from(posted.taken.max(0)).unwrap_or(0);
    let short = u128::try_from(posted.short.max(0)).unwrap_or(0);
    post(
        db,
        tx,
        "deposit_restore",
        &[
            LedgerLine::debit(LedgerAccount::ClientCustody, None, token, taken)
                .with_chain_transfer(row.id),
            LedgerLine::credit(LedgerAccount::ClientAvailable, Some(owner), token, taken)
                .with_chain_transfer(row.id),
            LedgerLine::debit(LedgerAccount::ClientCustody, None, token, short)
                .with_chain_transfer(row.id)
                .with_code("shortfall_close"),
            LedgerLine::credit(LedgerAccount::Shortfall, Some(owner), token, short)
                .with_chain_transfer(row.id)
                .with_code("shortfall_close"),
        ],
    )
    .await
}

/// `approved` to `restricted` by the venue's system staff. Never back to `approved`.
async fn restrict(tx: &mut Transaction<'_, Postgres>, account_id: Uuid) -> Result<()> {
    let status: String = sqlx::query_scalar("SELECT status::TEXT FROM accounts WHERE id = $1")
        .bind(account_id)
        .fetch_one(&mut **tx)
        .await?;
    if status != "approved" {
        return Ok(());
    }
    let system = policy::system_staff(&mut **tx, crate::venue::id()).await?;
    sqlx::query("SELECT apply_account_status($1, 'restricted'::account_status, $2, $3)")
        .bind(account_id)
        .bind(system)
        .bind(REORG_REASON)
        .execute(&mut **tx)
        .await
        .map_err(ExchangeError::from_raised)?;
    Ok(())
}

/// The owner's chain deposits, newest first, with the current agreed confirmation count.
pub async fn list(db: &Db, account_id: Uuid) -> Result<Vec<crate::models::api::ApiDeposit>> {
    let venue_id = crate::venue::id();
    let rows = sqlx::query(
        r#"
        SELECT id, token_ticker, amount::TEXT AS amount, status::TEXT AS status, tx_hash, output_index, address, created_at
        FROM chain_transfers WHERE venue_id = $1 AND account_id = $2 ORDER BY created_at DESC
        "#,
    )
    .bind(venue_id)
    .bind(account_id)
    .fetch_all(&db.postgres)
    .await?;
    let mut views: std::collections::HashMap<
        String,
        (Vec<chain::Observation>, Option<AssetPolicy>),
    > = std::collections::HashMap::new();
    let mut deposits = Vec::with_capacity(rows.len());
    for row in rows {
        let token: String = row.try_get("token_ticker")?;
        if !views.contains_key(&token) {
            let observations = chain::observations(&db.postgres, venue_id, &token).await?;
            let policy = policy::effective_policy(&db.postgres, venue_id, &token).await?;
            views.insert(token.clone(), (observations, policy));
        }
        let (observations, policy) = &views[&token];
        let tx_hash: String = row.try_get("tx_hash")?;
        let output_index: i32 = row.try_get("output_index")?;
        let reports: Vec<&chain::Observation> = observations
            .iter()
            .filter(|o| o.tx_hash == tx_hash && o.output_index == output_index)
            .collect();
        let confirmations =
            match chain::agreement(&reports, policy.as_ref().map_or(2, |p| p.min_sources)) {
                Agreement::Agreed { confirmations, .. } => confirmations,
                _ => 0,
            };
        deposits.push(crate::models::api::ApiDeposit {
            id: row.try_get("id")?,
            token_ticker: token.clone(),
            amount: row.try_get("amount")?,
            status: row.try_get("status")?,
            tx_hash,
            output_index,
            address: row.try_get("address")?,
            confirmations,
            confirmations_credit: policy.as_ref().map(|p| p.confirmations_credit),
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(deposits)
}
