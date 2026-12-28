//! `fiat_enable --actor <staff_uuid> --reason <text>`
//!
//! Opens VND credits and withdrawals once the venue has `client`, `fee_tax`, and `house`
//! bank accounts. Missing any of the three returns `FIAT_INCOMPLETE`. Actor must be
//! `reconciliation`.

use anyhow::{bail, Result};
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "reason"])?;
    let actor = flags.uuid("actor")?;
    let reason = flags.required("reason")?.trim();
    if reason.is_empty() {
        bail!("--reason must not be empty");
    }
    let db = cli::connect_as_staff(actor).await?;
    sqlx::query("SELECT venue_fiat_enable_ops($1, $2, $3)")
        .bind(backend::venue::id())
        .bind(actor)
        .bind(reason)
        .execute(&db.postgres)
        .await
        .map_err(|error| cli::coded(backend::errors::ExchangeError::from_raised(error)))?;
    println!("VND: credits and withdrawals enabled");
    Ok(())
}
