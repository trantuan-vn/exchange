//! `fiatd`: bank statements, VND matching, `fiat_settle`, VND reconciliation. Venue `vn` only.
//! Never signs a chain transaction. Built without `hot-signer`.
//!
//! `FIAT_TICK_MS` (default 5000), `FIATD_METRICS_ADDR` (default 127.0.0.1:9092).

use std::time::Duration;

use anyhow::{bail, Context, Result};
use backend::db::Db;
use backend::kyc::cli;

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    if !backend::venue::is_vn() {
        bail!("fiatd runs on venue vn only");
    }
    let material = backend::secrets::open(backend::secrets::Workload::Fiatd).await?;
    let (seal, hmac) = material.pii().context("fiatd needs pii keys in Vault")?;
    backend::kyc::crypto::PiiKeys::install_process_keys(seal.expose(), hmac.expose())
        .map_err(cli::coded)?;
    let keys = backend::kyc::keys().map_err(cli::coded)?;
    let every = Duration::from_millis(
        std::env::var("FIAT_TICK_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(5000),
    );
    let metrics_addr =
        std::env::var("FIATD_METRICS_ADDR").unwrap_or_else(|_| "127.0.0.1:9092".to_string());
    tokio::spawn(async move {
        if let Err(error) = backend::metrics::serve(&metrics_addr).await {
            log::error!("metrics server stopped: {error}");
        }
    });
    let db = Db::connect_material(&material).await?;
    let feed = backend::fiat::Scripted;
    loop {
        match backend::fiat::tick(&db, &keys, &feed).await {
            Ok(Some(recon)) if !recon.clean => {
                log::warn!(
                    "VND reconciliation is dirty: {}",
                    recon.reason.as_deref().unwrap_or("unknown")
                );
            }
            Ok(_) => {}
            Err(error) => log::error!("fiat tick failed: {error}"),
        }
        tokio::time::sleep(every).await;
    }
}
