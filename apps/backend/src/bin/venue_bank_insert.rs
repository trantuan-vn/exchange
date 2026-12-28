//! `venue_bank_insert --actor <staff_uuid> --actor-b <staff_uuid> --purpose client|fee_tax|house
//!  --account <digits> --reason <text>`
//!
//! Insert only. Two `legal` staff. The three purposes must exist, with distinct account numbers,
//! before `fiat_enable`. The account number is sealed; this process prints the purpose and the
//! row id, never the number.

use anyhow::{bail, Result};
use backend::fiat;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "actor-b", "purpose", "account", "reason"])?;
    let actor = flags.uuid("actor")?;
    let actor_b = flags.uuid("actor-b")?;
    let purpose = flags.required("purpose")?.trim();
    if !fiat::is_venue_bank_purpose(purpose) {
        bail!("--purpose must be client, fee_tax, or house");
    }
    let account = flags.required("account")?;
    let digits = fiat::digits(account);
    if !(6..=20).contains(&digits.len()) {
        bail!("--account must have 6 to 20 digits");
    }
    let reason = flags.required("reason")?.trim();
    if reason.is_empty() {
        bail!("--reason must not be empty");
    }

    let db = cli::connect_as_staff(actor).await?;
    let keys = backend::kyc::keys().map_err(cli::coded)?;
    let id =
        fiat::insert_venue_bank_account_ops(&db, &keys, purpose, &digits, actor, actor_b, reason)
            .await
            .map_err(cli::coded)?;
    println!("{purpose}: inserted {id}");
    Ok(())
}
