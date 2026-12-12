//! VND fee and tax sweep. The ledger moves only after both bank statement lines exist.

use sqlx::Row;
use uuid::Uuid;

use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::errors::Result;
use crate::venue;

use super::raised;

pub async fn request(
    db: &Db,
    kind: &str,
    amount: u128,
    actor_a: Uuid,
    actor_b: Uuid,
) -> Result<Uuid> {
    let id: Uuid = sqlx::query_scalar("SELECT sweep_request($1, $2, $3::numeric, $4, $5)")
        .bind(venue::id())
        .bind(kind)
        .bind(amount.to_string())
        .bind(actor_a)
        .bind(actor_b)
        .fetch_one(&db.postgres)
        .await
        .map_err(raised)?;
    Ok(id)
}

/// Post every `awaiting_bank` request that already has both statement lines.
/// A posted request returns its existing `tx_id`.
pub async fn post_ready(db: &Db) -> Result<Vec<Uuid>> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM sweep_requests WHERE venue_id = $1 AND status = 'awaiting_bank' ORDER BY created_at",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let mut posted = Vec::new();
    for id in ids {
        if let Some(tx_id) = settle(db, id).await? {
            posted.push(tx_id);
        }
    }
    Ok(posted)
}

pub async fn settle(db: &Db, id: Uuid) -> Result<Option<Uuid>> {
    let row = sqlx::query(
        "SELECT kind, pool::text AS pool, amount::text AS amount, reference, status, tx_id, venue_id
         FROM sweep_requests WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&db.postgres)
    .await?;
    let status: String = row.get("status");
    if status == "posted" {
        return Ok(row.get("tx_id"));
    }
    let amount: u128 = row.get::<String, _>("amount").parse()?;
    let reference: String = row.get("reference");
    let kind: String = row.get("kind");
    let pool: String = row.get("pool");
    let venue_id: String = row.get("venue_id");
    let (out_purpose, credit_account) = if pool == "house" {
        ("house", LedgerAccount::BankHouse)
    } else {
        ("client", LedgerAccount::BankClient)
    };
    let lines = sqlx::query(
        "SELECT l.amount::text AS amount, a.purpose::text AS purpose
         FROM bank_statement_lines l
         JOIN venue_bank_accounts a ON a.id = l.venue_bank_account_id
         WHERE a.venue_id = $1 AND l.narrative = $2",
    )
    .bind(&venue_id)
    .bind(&reference)
    .fetch_all(&db.postgres)
    .await?;
    let mut client_out = false;
    let mut fee_in = false;
    for line in lines {
        let value: i128 = line.get::<String, _>("amount").parse().unwrap_or(0);
        let purpose: String = line.get("purpose");
        if purpose == out_purpose && value == -(amount as i128) {
            client_out = true;
        }
        if purpose == "fee_tax" && value == amount as i128 {
            fee_in = true;
        }
    }
    if !client_out || !fee_in {
        return Ok(None);
    }
    let code = if kind == "tax" {
        "tax_sweep"
    } else {
        "fee_sweep"
    };
    let tx_id = Uuid::new_v4();
    let command_id = Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("sweep:{id}").as_bytes());
    let mut tx = db.begin_transaction().await?;
    let ledger = vec![
        LedgerLine::debit(LedgerAccount::BankFeeTax, None, "VND", amount).with_code(code),
        LedgerLine::credit(credit_account, None, "VND", amount).with_code(code),
    ];
    db.post_ledger(&mut tx, tx_id, command_id, code, &ledger)
        .await?;
    sqlx::query("UPDATE sweep_requests SET status = 'posted', tx_id = $2 WHERE id = $1 AND status = 'awaiting_bank'")
        .bind(id)
        .bind(tx_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await.map_err(raised)?;
    Ok(Some(tx_id))
}
