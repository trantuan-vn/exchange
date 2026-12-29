//! `custodyd`: block sources, deposits, broadcast of signed bodies, chain reconciliation.
//! Never signs and never matches orders. Built without `hot-signer`.
//!
//! `CUSTODY_TICK_MS` (default 5000), `CUSTODYD_METRICS_ADDR` (default 127.0.0.1:9091).
//! Each token runs on the chain its policy declares, through the RPC URLs of its sources.
//! `CUSTODY_CHAIN=sim` forces the sim chain for every token and needs a `test-tools` build.

use std::time::Duration;

use anyhow::{bail, Result};
use backend::db::Db;
use backend::kyc::cli;

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let every = Duration::from_millis(
        std::env::var("CUSTODY_TICK_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(5000),
    );
    let metrics_addr =
        std::env::var("CUSTODYD_METRICS_ADDR").unwrap_or_else(|_| "127.0.0.1:9091".to_string());
    tokio::spawn(async move {
        if let Err(error) = backend::metrics::serve(&metrics_addr).await {
            log::error!("metrics server stopped: {error}");
        }
    });
    let forced_sim = match std::env::var("CUSTODY_CHAIN").as_deref() {
        #[cfg(feature = "test-tools")]
        Ok("sim") => true,
        Ok(other) if !other.is_empty() => {
            bail!("CUSTODY_CHAIN={other} has no adapter in this build")
        }
        _ => false,
    };
    let material = backend::secrets::open(backend::secrets::Workload::Custodyd).await?;
    let db = Db::connect_material(&material).await?;
    log::info!("custodyd on venue {}", backend::venue::id());
    loop {
        let pass = match forced_sim {
            #[cfg(feature = "test-tools")]
            true => backend::custody::tick(&db, &backend::custody::sim::SimChain).await,
            _ => backend::custody::tick_declared(&db).await,
        };
        match pass {
            Ok(results) => {
                for recon in results.iter().filter(|recon| !recon.clean) {
                    log::warn!(
                        "reconciliation of {} is dirty: {}",
                        recon.token,
                        recon.reason.as_deref().unwrap_or("unknown")
                    );
                }
            }
            Err(error) => log::error!("custody tick failed: {error}"),
        }
        tokio::time::sleep(every).await;
    }
}
