//! `kyc_view --actor <staff_uuid> --account <uuid>`
//!
//! Prints the decrypted application to stdout. The view is written to `audit_log` as `kyc_view`
//! before anything is printed; the audit row carries ids only.

use anyhow::{bail, Result};
use backend::errors::ExchangeError;
use backend::kyc::cli::{self, Flags};
use backend::kyc::{self, applications};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "account"])?;
    let actor = flags.uuid("actor")?;
    let account_id = flags.uuid("account")?;
    let db = cli::connect_as_staff(actor).await?;
    let keys = kyc::keys().map_err(cli::coded)?;
    let account = match db.get_account(account_id).await {
        Ok(account) => account,
        Err(ExchangeError::Database(sqlx::Error::RowNotFound)) => {
            bail!(
                "account {account_id} not found on venue {}",
                backend::venue::id()
            )
        }
        Err(error) => return Err(cli::coded(error)),
    };
    let view = applications::load_view(&db, &keys, &account)
        .await
        .map_err(cli::coded)?;
    let screening = match view.application_id {
        Some(application_id) => db
            .screening_results(application_id)
            .await
            .map_err(cli::coded)?,
        None => Vec::new(),
    };
    let screening: Vec<serde_json::Value> = screening
        .iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "at": row.at,
                "list_name": row.list_name,
                "list_version": row.list_version,
                "outcome": row.outcome,
                "decided_by": row.decided_by,
                "notes": row.notes,
            })
        })
        .collect();

    db.audit(
        None,
        "kyc_view",
        None,
        serde_json::json!({
            "account_id": account.id,
            "staff_id": actor,
            "application_id": view.application_id,
        }),
    )
    .await
    .map_err(cli::coded)?;

    let output = serde_json::json!({
        "account_id": account.id,
        "signing_address": account.signing_address,
        "status": account.status,
        "investor_class": account.investor_class,
        "party_id": account.party_id,
        "application": view,
        "screening_results": screening,
    });
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
