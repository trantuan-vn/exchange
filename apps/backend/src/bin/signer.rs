//! `signer`: the only process that signs hot. Build with `--bin signer --features hot-signer`.
//! Signs `approved` hot and warm requests within limits and approved wallet transfers; writes
//! attempts and signatures only, never `ledger_entries`.
//!
//! `HOT_KEY_FILE` is read here and nowhere else. A path inside a git worktree stops the process.
//! `SIGNER_TICK_MS` (default 2000).

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, Result};
use backend::custody::signer::{self, KeyFileSigner};
use backend::db::Db;
use backend::kyc::cli;

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let path = PathBuf::from(
        std::env::var("HOT_KEY_FILE").map_err(|_| anyhow!("HOT_KEY_FILE is not set"))?,
    );
    let key = KeyFileSigner::load(&path).map_err(cli::coded)?;
    let every = Duration::from_millis(
        std::env::var("SIGNER_TICK_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(2000),
    );
    let material = backend::secrets::open(backend::secrets::Workload::Signer).await?;
    let db = Db::connect_material(&material).await?;
    log::info!("signer on venue {}", backend::venue::id());
    loop {
        match signer::sign_ready(&db, &key).await {
            Ok(signed) if !signed.is_empty() => {
                log::info!("signed {} withdrawal attempts", signed.len())
            }
            Ok(_) => {}
            Err(error) => log::error!("signer pass failed: {error}"),
        }
        tokio::time::sleep(every).await;
    }
}
