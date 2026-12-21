use anyhow::Context;
use backend::config::Config;
use backend::db::Db;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Non-secret config. Secret values in `.env` are a seed for Vault, not for this process.
    let _ = dotenvy::from_path(".env.defaults");
    let _ = dotenvy::from_path_override(".env");
    backend::secrets::scrub_process_env();

    // rustls 0.23 will not pick a provider when both ring and aws-lc-rs are present.
    let _ = rustls::crypto::ring::default_provider().install_default();

    env_logger::init();
    let role = std::env::args().nth(1).unwrap_or_else(|| "all".to_string());
    apply_role_timeout();

    if let Err(error) = backend::ops::reject_vn_test_tools() {
        eprintln!("{error}");
        std::process::exit(1);
    }
    if let Err(error) = backend::boot::reject_extra_database() {
        eprintln!("{error}");
        std::process::exit(1);
    }

    let material = backend::secrets::open(backend::secrets::Workload::Backend).await?;
    if !backend::venue::is_internal() {
        backend::kyc::crypto::PiiKeys::install_from_material(&material)
            .map_err(|error| anyhow::anyhow!("sealed book pii: {error}"))?;
        // edge-ws does not store identity images and has no object-storage keys.
        if role != "edge-ws" {
            backend::kyc::documents::DocumentStore::from_env().map_err(|error| {
                anyhow::anyhow!("sealed book needs KYC_STORE or object storage: {error}")
            })?;
        }
    }

    // ===============================
    // Load configuration
    // ===============================
    let config = Config::load().context("Failed to load configuration")?;

    log::info!("Starting exchange with configuration:");
    log::info!("  Markets: {}", config.markets.len());
    log::info!("  Tokens: {}", config.tokens.len());

    // ===============================
    // Connect to databases
    // ===============================
    let db = if role == "edge-ws" {
        Db::connect_replica_only(&material).await
    } else {
        Db::connect_material(&material).await
    }
    .context("Failed to connect to databases")?;
    if let Err(error) = backend::boot::reject_unsealed(&db).await {
        eprintln!("{error}");
        std::process::exit(1);
    }
    if let Err(error) = backend::boot::reject_residency(&db).await {
        eprintln!("{error}");
        std::process::exit(1);
    }
    backend::metrics::set_residency_ok();
    if role == "edge-ws" {
        log::info!("Connected to the PostgreSQL replica");
    } else {
        log::info!("Connected to PostgreSQL and ClickHouse");
    }
    backend::process::run(db).await
}

/// Role timeouts from spec scale section 11. The all-in-one process keeps the
/// database default so local and CI work is not cut at 2 seconds.
fn apply_role_timeout() {
    let role = std::env::args().nth(1).unwrap_or_else(|| "all".to_string());
    let timeout = match role.as_str() {
        "edge-api" | "edge-ws" | "ops" => Some("2s"),
        "sequencer" => Some("5s"),
        _ => None,
    };
    if let Some(timeout) = timeout {
        std::env::set_var("PG_STATEMENT_TIMEOUT", timeout);
    }
}
