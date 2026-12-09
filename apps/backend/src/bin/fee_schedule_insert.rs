//! `fee_schedule_insert --actor <staff_uuid> --maker <bps> --taker <bps> [--vat <bps>]
//!  [--market <market_id>] [--announced-at <rfc3339>] [--effective-at <rfc3339>] [--opening true|false]`
//!
//! Insert only, on the process venue. `--announced-at` defaults to now. A non-opening row needs
//! `--effective-at` at least 30 days after it; the database refuses anything sooner.
//! The opening row is venue-wide, at most one per venue, and takes effect when announced.

use anyhow::{bail, Context, Result};
use backend::db::fees::NewFeeSchedule;
use backend::kyc::cli::{self, Flags};
use chrono::{DateTime, Utc};

fn bps(flags: &Flags, name: &str, default: Option<i32>) -> Result<i32> {
    let value = match (flags.optional(name), default) {
        (Some(value), _) => value
            .parse()
            .with_context(|| format!("--{name} must be an integer"))?,
        (None, Some(default)) => default,
        (None, None) => bail!("missing --{name}"),
    };
    if !(0..=10_000).contains(&value) {
        bail!("--{name} must be between 0 and 10000");
    }
    Ok(value)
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
        "market",
        "maker",
        "taker",
        "vat",
        "announced-at",
        "effective-at",
        "opening",
    ])?;
    let actor = flags.uuid("actor")?;
    let market_id = flags
        .optional("market")
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let maker_fee_bps = bps(&flags, "maker", None)?;
    let taker_fee_bps = bps(&flags, "taker", None)?;
    let vat_bps = bps(&flags, "vat", Some(0))?;
    let opening = match flags.optional("opening") {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => bail!("--opening must be true or false, got {other}"),
    };
    if opening && market_id.is_some() {
        bail!("the opening schedule is venue-wide; drop --market");
    }
    let announced_at = timestamp(&flags, "announced-at")?.unwrap_or_else(Utc::now);
    let effective_at = match timestamp(&flags, "effective-at")? {
        Some(at) => at,
        None if opening => announced_at,
        None => bail!("missing --effective-at"),
    };

    let db = cli::connect_as_staff(actor).await?;
    if let Some(market_id) = market_id {
        db.get_market(market_id).await.map_err(cli::coded)?;
    }
    let schedule = db
        .insert_fee_schedule(&NewFeeSchedule {
            venue_id: backend::venue::id().to_string(),
            market_id: market_id.map(str::to_string),
            maker_fee_bps,
            taker_fee_bps,
            vat_bps,
            announced_at,
            effective_at,
            opening,
            created_by: actor,
        })
        .await
        .map_err(cli::coded)?;
    println!(
        "fee schedule {} on venue {} ({}): maker {} taker {} vat {} bps, effective {}",
        schedule.id,
        schedule.venue_id,
        schedule.market_id.as_deref().unwrap_or("all markets"),
        schedule.maker_fee_bps,
        schedule.taker_fee_bps,
        schedule.vat_bps,
        schedule.effective_at.to_rfc3339(),
    );
    Ok(())
}
