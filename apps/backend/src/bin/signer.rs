//! `signer`: the only process that signs hot. Build with `--bin signer --features hot-signer`.
//! Signs `approved` hot and warm requests within limits and approved wallet transfers; writes
//! attempts and signatures only, never `ledger_entries`.
//!
//! Talks only to the onshore MPC coordinator (`MPC_COORDINATOR_URL`). It does not read
//! `HOT_KEY_FILE`, does not open a share, and does not call participant URLs.
//! `SIGNER_TICK_MS` (default 2000).

use std::time::Duration;

use anyhow::Result;
use backend::custody::signer;
use backend::db::Db;
use backend::kyc::cli;

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let mpc = backend::custody::mpc::signer_from_env().map_err(anyhow::Error::msg)?;
    let every = Duration::from_millis(
        std::env::var("SIGNER_TICK_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(2000),
    );
    let material = backend::secrets::open(backend::secrets::Workload::Signer).await?;
    let db = Db::connect_material(&material).await?;
    log::info!("signer on venue {}", backend::venue::id());
    // Addresses on real chains derive from this public point.
    if let Err(error) = backend::custody::adapter::keys::publish(&db, mpc.public_key()).await {
        log::error!("custody public key not published: {error}");
    }
    loop {
        match signer::sign_ready(&db, &mpc).await {
            Ok(signed) if !signed.is_empty() => {
                log::info!("signed {} withdrawal attempts", signed.len())
            }
            Ok(_) => {}
            Err(error) => log::error!("signer pass failed: {error}"),
        }
        tokio::time::sleep(every).await;
    }
}
