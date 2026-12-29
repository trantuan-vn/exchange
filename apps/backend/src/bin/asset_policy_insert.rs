//! `asset_policy_insert --actor <staff_uuid> --token <ticker> --confirmations-credit <n>
//!  --confirmations-final <n> --dust <atoms> --min-withdrawal <atoms> --gas <atoms>
//!  --hot-per-tx <atoms> --hot-daily <atoms> --warm-per-tx <atoms> --warm-daily <atoms>
//!  --account-per-tx <atoms> --account-daily <atoms> --pattern <regex>
//!  [--tolerance <atoms>] [--max-age-seconds <n>] [--requires-memo true|false] [--min-sources <n>]
//!  [--network sim|bitcoin|evm|other] [--network-id <id>] [--contract <address>]
//!  [--announced-at <rfc3339>] [--effective-at <rfc3339>] [--opening true|false]`
//!
//! Insert only. The opening row of an asset may take effect at once. A later row that changes
//! `dust` or `min-withdrawal` needs `--effective-at` 30 days after `--announced-at`.

use anyhow::{bail, Context, Result};
use backend::custody::policy::{self, NewAssetPolicy};
use backend::kyc::cli::{self, Flags};
use chrono::{DateTime, Utc};

fn atoms(flags: &Flags, name: &str, default: Option<u128>) -> Result<u128> {
    match (flags.optional(name), default) {
        (Some(value), _) => value
            .parse()
            .with_context(|| format!("--{name} must be an integer string")),
        (None, Some(default)) => Ok(default),
        (None, None) => bail!("missing --{name}"),
    }
}

fn int(flags: &Flags, name: &str, default: Option<i32>) -> Result<i32> {
    match (flags.optional(name), default) {
        (Some(value), _) => value
            .parse()
            .with_context(|| format!("--{name} must be an integer")),
        (None, Some(default)) => Ok(default),
        (None, None) => bail!("missing --{name}"),
    }
}

fn boolean(flags: &Flags, name: &str) -> Result<bool> {
    match flags.optional(name) {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(other) => bail!("--{name} must be true or false, got {other}"),
    }
}

fn timestamp(flags: &Flags, name: &str) -> Result<Option<DateTime<Utc>>> {
    flags
        .optional(name)
        .map(|value| {
            DateTime::parse_from_rfc3339(value)
                .map(|at| at.with_timezone(&Utc))
                .with_context(|| format!("--{name} must be RFC 3339"))
        })
        .transpose()
}

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&[
        "actor",
        "token",
        "confirmations-credit",
        "confirmations-final",
        "dust",
        "min-withdrawal",
        "gas",
        "hot-per-tx",
        "hot-daily",
        "warm-per-tx",
        "warm-daily",
        "account-per-tx",
        "account-daily",
        "tolerance",
        "max-age-seconds",
        "requires-memo",
        "pattern",
        "min-sources",
        "announced-at",
        "effective-at",
        "opening",
        "network",
        "network-id",
        "contract",
    ])?;
    let actor = flags.uuid("actor")?;
    let opening = boolean(&flags, "opening")?;
    let announced_at = timestamp(&flags, "announced-at")?.unwrap_or_else(Utc::now);
    let effective_at = match timestamp(&flags, "effective-at")? {
        Some(at) => at,
        None if opening => announced_at,
        None => bail!("missing --effective-at"),
    };
    let new = NewAssetPolicy {
        token_ticker: flags.required("token")?.trim().to_string(),
        confirmations_credit: int(&flags, "confirmations-credit", None)?,
        confirmations_final: int(&flags, "confirmations-final", None)?,
        dust_atoms: atoms(&flags, "dust", None)?,
        min_withdrawal_atoms: atoms(&flags, "min-withdrawal", None)?,
        gas_atoms: atoms(&flags, "gas", None)?,
        hot_per_tx: atoms(&flags, "hot-per-tx", None)?,
        hot_daily: atoms(&flags, "hot-daily", None)?,
        warm_per_tx: atoms(&flags, "warm-per-tx", None)?,
        warm_daily: atoms(&flags, "warm-daily", None)?,
        account_per_tx: atoms(&flags, "account-per-tx", None)?,
        account_daily: atoms(&flags, "account-daily", None)?,
        recon_tolerance_atoms: atoms(&flags, "tolerance", Some(0))?,
        recon_max_age_seconds: int(&flags, "max-age-seconds", Some(3600))?,
        requires_memo: boolean(&flags, "requires-memo")?,
        address_pattern: flags.required("pattern")?.to_string(),
        min_sources: int(&flags, "min-sources", Some(2))?,
        announced_at,
        effective_at,
        opening,
        created_by: actor,
        network: flags.optional("network").unwrap_or("").trim().to_string(),
        network_id: flags
            .optional("network-id")
            .unwrap_or("")
            .trim()
            .to_string(),
        contract: flags
            .optional("contract")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
    };
    let db = cli::connect_as_staff(actor).await?;
    let id = policy::insert_asset_policy(&db, &new)
        .await
        .map_err(cli::coded)?;
    println!(
        "asset policy {id} for {} on venue {}, effective {}",
        new.token_ticker,
        backend::venue::id(),
        new.effective_at.to_rfc3339()
    );
    Ok(())
}
