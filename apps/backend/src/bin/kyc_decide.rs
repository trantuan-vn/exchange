//! `kyc_decide --actor <staff_uuid> --account <uuid> --status <status> --reason <text>`
//!
//! Every status change goes through the database function `apply_account_status`.

use anyhow::{anyhow, bail, Result};
use backend::kyc::cli::{self, Flags};
use backend::kyc::validate_reason;
use backend::models::domain::AccountStatus;

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "account", "status", "reason"])?;
    let actor = flags.uuid("actor")?;
    let account = flags.uuid("account")?;
    let status: AccountStatus = flags
        .required("status")?
        .parse()
        .map_err(|error: String| anyhow!(error))?;
    let reason = flags.required("reason")?.trim();
    if reason.is_empty() {
        bail!("--reason must not be empty");
    }
    if let Err(message) = validate_reason(reason) {
        bail!("INVALID_PARAMETER: {message}");
    }

    let db = cli::connect_as_staff(actor).await?;
    db.apply_account_status(account, status, actor, Some(reason))
        .await
        .map_err(cli::coded)?;
    println!("account {account} -> {status}");
    Ok(())
}
