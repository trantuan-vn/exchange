//! Staff review of a VND deposit that automatic matching left in suspense.
//! Rematch credits the one approved customer whose account and name already match.
//! Refund pays the counterparty back. Both need two reconciliation officers.

use rand::Rng;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::{digits, normalize_name, profile_name, CROCKFORD, VND};
use crate::custody::{notify, policy};
use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::kyc::PiiKeys;

#[derive(Debug, Clone)]
pub struct OpenRefund {
    pub action_id: Uuid,
    pub inbound_line_id: Uuid,
    pub amount: u128,
}

#[derive(Debug, Clone)]
pub struct UnmatchedLine {
    pub id: Uuid,
    pub bank_ref: String,
    pub amount: String,
    pub narrative: String,
    pub status: String,
    pub imported_at: chrono::DateTime<chrono::Utc>,
    pub last4: Option<String>,
    pub counterparty_name: Option<String>,
    pub suggested_account_id: Option<Uuid>,
    pub can_rematch: bool,
    pub can_refund: bool,
    pub block_reason: Option<String>,
}

fn raised(error: sqlx::Error) -> ExchangeError {
    ExchangeError::from_raised(error)
}

fn last4(number: &str) -> String {
    let digits = digits(number);
    digits
        .chars()
        .rev()
        .take(4)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

/// The open refund whose reference is in this outgoing narrative.
pub async fn open_refund(
    tx: &mut Transaction<'_, Postgres>,
    venue_id: &str,
    narrative: &str,
) -> Result<Option<OpenRefund>> {
    let row = sqlx::query(
        r#"
        SELECT a.id, a.statement_line_id, l.amount::TEXT AS amount
        FROM fiat_unmatched_actions a
        JOIN bank_statement_lines l ON l.id = a.statement_line_id
        WHERE a.venue_id = $1 AND a.kind = 'refund' AND a.status = 'awaiting_bank'
          AND position(a.reference_code IN upper($2)) > 0
        ORDER BY a.created_at
        LIMIT 1
        FOR UPDATE OF a
        "#,
    )
    .bind(venue_id)
    .bind(narrative)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(OpenRefund {
        action_id: row.try_get("id")?,
        inbound_line_id: row.try_get("statement_line_id")?,
        amount: crate::custody::atoms(&row, "amount")?,
    }))
}

async fn owner_for_line(
    db: &Db,
    account_hmac: Option<&[u8]>,
    name_hmac: Option<&[u8]>,
) -> Result<Option<Uuid>> {
    let (Some(account_hmac), Some(name_hmac)) = (account_hmac, name_hmac) else {
        return Ok(None);
    };
    let row = sqlx::query(
        r#"
        SELECT c.account_id, c.kind, c.name_hmac, a.status::TEXT AS status,
               a.investor_class::TEXT AS investor_class
        FROM client_bank_accounts c
        JOIN accounts a ON a.id = c.account_id
        WHERE c.venue_id = $1 AND c.account_hmac = $2
        "#,
    )
    .bind(crate::venue::id())
    .bind(account_hmac)
    .fetch_optional(&db.postgres)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let stored_name: Vec<u8> = row.try_get("name_hmac")?;
    let status: String = row.try_get("status")?;
    let kind: String = row.try_get("kind")?;
    let class: Option<String> = row.try_get("investor_class")?;
    let kind_ok = if class.as_deref() == Some("foreign") {
        kind == "dedicated"
    } else {
        kind == "linked"
    };
    if stored_name.as_slice() != name_hmac || status != "approved" || !kind_ok {
        return Ok(None);
    }
    Ok(Some(row.try_get("account_id")?))
}

async fn destination_for_line(
    db: &Db,
    keys: &PiiKeys,
    ciphertext: Option<&[u8]>,
    account_hmac: Option<&[u8]>,
) -> Result<Option<String>> {
    if let Some(ciphertext) = ciphertext {
        return Ok(Some(keys.open_string(ciphertext)?));
    }
    let Some(account_hmac) = account_hmac else {
        return Ok(None);
    };
    let stored: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT account_ciphertext FROM client_bank_accounts WHERE venue_id = $1 AND account_hmac = $2",
    )
    .bind(crate::venue::id())
    .bind(account_hmac)
    .fetch_optional(&db.postgres)
    .await?;
    match stored {
        Some(bytes) => Ok(Some(keys.open_string(&bytes)?)),
        None => Ok(None),
    }
}

pub async fn list(db: &Db, keys: &PiiKeys) -> Result<Vec<UnmatchedLine>> {
    let rows = sqlx::query(
        r#"
        SELECT l.id, l.bank_ref, l.amount::TEXT AS amount, l.narrative, l.status, l.imported_at,
               l.counterparty_account_hmac, l.counterparty_name_hmac,
               l.counterparty_account_ciphertext, l.counterparty_name_ciphertext
        FROM bank_statement_lines l
        JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
        WHERE v.venue_id = $1 AND v.purpose = 'client' AND l.amount > 0
          AND l.status IN ('unmatched', 'returning')
        ORDER BY l.imported_at
        "#,
    )
    .bind(crate::venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let mut out = Vec::new();
    for row in rows {
        let account_hmac: Option<Vec<u8>> = row.try_get("counterparty_account_hmac")?;
        let name_hmac: Option<Vec<u8>> = row.try_get("counterparty_name_hmac")?;
        let account_cipher: Option<Vec<u8>> = row.try_get("counterparty_account_ciphertext")?;
        let name_cipher: Option<Vec<u8>> = row.try_get("counterparty_name_ciphertext")?;
        let status: String = row.try_get("status")?;
        let owner = owner_for_line(db, account_hmac.as_deref(), name_hmac.as_deref()).await?;
        let destination =
            destination_for_line(db, keys, account_cipher.as_deref(), account_hmac.as_deref())
                .await?;
        let counterparty_name = match name_cipher.as_deref() {
            Some(bytes) => Some(normalize_name(&keys.open_string(bytes)?)),
            None => match owner {
                Some(account_id) => profile_name(db, keys, account_id).await.ok(),
                None => None,
            },
        };
        let credits_enabled = policy::controls(&db.postgres, crate::venue::id(), VND)
            .await?
            .is_some_and(|controls| controls.credits_enabled);
        let can_rematch = status == "unmatched" && owner.is_some() && credits_enabled;
        let can_refund = status == "unmatched" && destination.is_some();
        let block_reason = if status == "returning" {
            Some("returning".to_string())
        } else if owner.is_none() {
            Some("name_or_account".to_string())
        } else if !credits_enabled {
            Some("credits_disabled".to_string())
        } else {
            None
        };
        out.push(UnmatchedLine {
            id: row.try_get("id")?,
            bank_ref: row.try_get("bank_ref")?,
            amount: row.try_get("amount")?,
            narrative: row.try_get("narrative")?,
            status,
            imported_at: row.try_get("imported_at")?,
            last4: destination.as_deref().map(last4),
            counterparty_name,
            suggested_account_id: owner,
            can_rematch,
            can_refund,
            block_reason,
        });
    }
    Ok(out)
}

pub async fn rematch(
    db: &Db,
    line_id: Uuid,
    actor_a: Uuid,
    actor_b: Uuid,
    reason: &str,
) -> Result<Uuid> {
    let controls = policy::controls(&db.postgres, crate::venue::id(), VND)
        .await?
        .ok_or(ExchangeError::FiatDisabled)?;
    if !controls.credits_enabled {
        return Err(ExchangeError::FiatDisabled);
    }
    let row = sqlx::query(
        r#"
        SELECT l.amount::TEXT AS amount, l.status, l.counterparty_account_hmac, l.counterparty_name_hmac,
               v.purpose::TEXT AS purpose
        FROM bank_statement_lines l
        JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
        WHERE l.id = $1 AND v.venue_id = $2
        "#,
    )
    .bind(line_id)
    .bind(crate::venue::id())
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::InvalidParameter {
        message: "statement line not found".to_string(),
    })?;
    let status: String = row.try_get("status")?;
    let purpose: String = row.try_get("purpose")?;
    let amount = crate::custody::atoms(&row, "amount")?;
    if purpose != "client" || status != "unmatched" {
        return Err(ExchangeError::InvalidParameter {
            message: "only an unmatched client deposit can be rematched".to_string(),
        });
    }
    let account_hmac: Option<Vec<u8>> = row.try_get("counterparty_account_hmac")?;
    let name_hmac: Option<Vec<u8>> = row.try_get("counterparty_name_hmac")?;
    let owner = owner_for_line(db, account_hmac.as_deref(), name_hmac.as_deref())
        .await?
        .ok_or(ExchangeError::InvalidParameter {
            message: "account and holder name do not identify one approved customer".to_string(),
        })?;
    let mut tx = db.begin_transaction().await?;
    let action_id: Uuid =
        sqlx::query_scalar("SELECT fiat_unmatched_rematch($1, $2, $3, $4, $5, $6)")
            .bind(crate::venue::id())
            .bind(line_id)
            .bind(owner)
            .bind(actor_a)
            .bind(actor_b)
            .bind(reason)
            .fetch_one(&mut *tx)
            .await
            .map_err(raised)?;
    db.post_ledger(
        &mut tx,
        Uuid::new_v4(),
        Uuid::new_v4(),
        "fiat_credit",
        &[
            LedgerLine::debit(LedgerAccount::Suspense, None, VND, amount)
                .with_statement_line(line_id)
                .with_code("fiat_credit"),
            LedgerLine::credit(LedgerAccount::ClientAvailable, Some(owner), VND, amount)
                .with_statement_line(line_id)
                .with_code("fiat_credit"),
        ],
    )
    .await?;
    notify::notify(
        &mut tx,
        owner,
        notify::event("deposit", line_id, VND, amount, "credited", None),
    )
    .await?;
    tx.commit().await?;
    Ok(action_id)
}

fn refund_reference() -> String {
    let mut rng = rand::thread_rng();
    let tail: String = (0..10)
        .map(|_| CROCKFORD[rng.gen_range(0..CROCKFORD.len())] as char)
        .collect();
    format!("RF{tail}")
}

pub async fn refund(
    db: &Db,
    keys: &PiiKeys,
    line_id: Uuid,
    actor_a: Uuid,
    actor_b: Uuid,
    reason: &str,
) -> Result<Uuid> {
    let row = sqlx::query(
        r#"
        SELECT l.status, l.counterparty_account_hmac, l.counterparty_account_ciphertext,
               v.purpose::TEXT AS purpose, l.amount::TEXT AS amount
        FROM bank_statement_lines l
        JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
        WHERE l.id = $1 AND v.venue_id = $2
        "#,
    )
    .bind(line_id)
    .bind(crate::venue::id())
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::InvalidParameter {
        message: "statement line not found".to_string(),
    })?;
    let status: String = row.try_get("status")?;
    let purpose: String = row.try_get("purpose")?;
    let amount: String = row.try_get("amount")?;
    if purpose != "client" || status != "unmatched" || amount.starts_with('-') {
        return Err(ExchangeError::InvalidParameter {
            message: "only an unmatched client deposit can be returned".to_string(),
        });
    }
    let account_hmac: Option<Vec<u8>> = row.try_get("counterparty_account_hmac")?;
    let cipher: Option<Vec<u8>> = row.try_get("counterparty_account_ciphertext")?;
    destination_for_line(db, keys, cipher.as_deref(), account_hmac.as_deref())
        .await?
        .ok_or(ExchangeError::InvalidParameter {
            message: "counterparty account is not available to return".to_string(),
        })?;
    let reference = refund_reference();
    let action_id: Uuid =
        sqlx::query_scalar("SELECT fiat_unmatched_refund($1, $2, $3, $4, $5, $6)")
            .bind(crate::venue::id())
            .bind(line_id)
            .bind(&reference)
            .bind(actor_a)
            .bind(actor_b)
            .bind(reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)?;
    Ok(action_id)
}

/// Send refunds that two officers have already approved.
pub async fn submit_ready(db: &Db, keys: &PiiKeys) -> Result<usize> {
    let Some(config) = super::feed::load_config(db, keys).await? else {
        return Ok(0);
    };
    let rows = sqlx::query(
        r#"
        SELECT a.id, a.reference_code, l.amount::TEXT AS amount,
               l.counterparty_account_hmac, l.counterparty_account_ciphertext
        FROM fiat_unmatched_actions a
        JOIN bank_statement_lines l ON l.id = a.statement_line_id
        WHERE a.venue_id = $1 AND a.kind = 'refund' AND a.status = 'awaiting_bank'
          AND a.submitted_at IS NULL
        ORDER BY a.created_at
        "#,
    )
    .bind(crate::venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let mut sent = 0;
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let reference: String = row.try_get("reference_code")?;
        let amount: String = row.try_get("amount")?;
        let account_hmac: Option<Vec<u8>> = row.try_get("counterparty_account_hmac")?;
        let cipher: Option<Vec<u8>> = row.try_get("counterparty_account_ciphertext")?;
        let Some(destination) =
            destination_for_line(db, keys, cipher.as_deref(), account_hmac.as_deref()).await?
        else {
            log::error!("refund {reference} has no counterparty account");
            continue;
        };
        let body = serde_json::json!({
            "reference": reference,
            "amount": amount,
            "destination_account": destination,
            "purpose": "hoan tra nap chua khop",
            "source_purpose": "client",
            "participant_id": config.participant_id,
        });
        let rail_ref = match config.kind.as_str() {
            "bank_api" => super::feed::submit_http_payout(&config, "/v1/payouts", &body).await?,
            "napas" => super::feed::submit_http_payout(&config, "/napas/v2/payment", &body).await?,
            "file" => {
                let name = format!("{reference}.json");
                super::feed::write_payout_file(&config, &name, &body).await?;
                name
            }
            _ => continue,
        };
        sqlx::query(
            "UPDATE fiat_unmatched_actions SET rail_ref = $2, submitted_at = CURRENT_TIMESTAMP WHERE id = $1 AND submitted_at IS NULL",
        )
        .bind(id)
        .bind(&rail_ref)
        .execute(&db.postgres)
        .await?;
        sent += 1;
        log::info!("submitted VND refund {reference}");
    }
    Ok(sent)
}
