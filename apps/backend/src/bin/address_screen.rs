//! `address_screen --actor <staff_uuid> --address <text> --asset <ticker> --list <name>
//!  --version <text> --outcome <clear|hit_sanctions|hit_pep|inconclusive>`
//!
//! Insert only. The latest row for the address decides; earlier rows are never changed.

use anyhow::{bail, Result};
use backend::kyc::cli::{self, Flags};

const OUTCOMES: [&str; 4] = ["clear", "hit_sanctions", "hit_pep", "inconclusive"];

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "address", "asset", "list", "version", "outcome"])?;
    let actor = flags.uuid("actor")?;
    let address = flags.required("address")?.trim();
    let asset = flags.required("asset")?.trim();
    let list_name = flags.required("list")?.trim();
    let list_version = flags.required("version")?.trim();
    let outcome = flags.required("outcome")?.trim();
    if address.is_empty() || asset.is_empty() || list_name.is_empty() || list_version.is_empty() {
        bail!("--address, --asset, --list and --version must not be empty");
    }
    if !OUTCOMES.contains(&outcome) {
        bail!("--outcome must be one of {}", OUTCOMES.join(", "));
    }
    let db = cli::connect_as_staff(actor).await?;
    let id = backend::custody::withdrawals::screen_address(
        &db,
        actor,
        asset,
        address,
        list_name,
        list_version,
        outcome,
    )
    .await
    .map_err(cli::coded)?;
    println!("address screening {id} for {asset} {address}: {outcome}");
    Ok(())
}
