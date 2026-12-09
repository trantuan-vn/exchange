//! `fx_rate_insert --actor <staff_uuid> --numerator <int> --denominator <int> [--effective-at <rfc3339>]`
//!
//! USDVND as a fraction, VND per USD. Insert only; `--effective-at` defaults to now.

use anyhow::{Context, Result};
use backend::kyc::cli::{self, Flags};
use chrono::{DateTime, Utc};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "numerator", "denominator", "effective-at"])?;
    let actor = flags.uuid("actor")?;
    let numerator: u128 = flags
        .required("numerator")?
        .parse()
        .context("--numerator must be an integer")?;
    let denominator: u128 = flags
        .required("denominator")?
        .parse()
        .context("--denominator must be an integer")?;
    let effective_at = match flags.optional("effective-at") {
        Some(value) => DateTime::parse_from_rfc3339(value)
            .context("--effective-at must be RFC 3339")?
            .with_timezone(&Utc),
        None => Utc::now(),
    };
    let db = cli::connect_as_staff(actor).await?;
    let id =
        backend::custody::beneficiary::insert_fx_rate(&db, numerator, denominator, effective_at)
            .await
            .map_err(cli::coded)?;
    println!(
        "fx rate {id}: USDVND = {numerator}/{denominator} from {}",
        effective_at.to_rfc3339()
    );
    Ok(())
}
