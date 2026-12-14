use anyhow::Context;
use backend::config::Config;
use backend::db::Db;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Non-secret config. Secret values in `.env` are a seed for Vault, not for this process.
    let _ = dotenvy::from_path(".env.defaults");
    let _ = dotenvy::from_path_override(".env");
    backend::secrets::scrub_process_env();

    env_logger::init();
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
        backend::kyc::documents::DocumentStore::from_env().map_err(|error| {
            anyhow::anyhow!("sealed book needs KYC_STORE or object storage: {error}")
        })?;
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
    let db = Db::connect_material(&material)
        .await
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
    log::info!("Connected to PostgreSQL and ClickHouse");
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
