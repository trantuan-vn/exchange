use std::net::SocketAddr;

use anyhow::Context;
use axum::Router;
use backend::api::rest;
use backend::api::ws;
use backend::config::Config;
use backend::db::Db;
use backend::engine::MatchingEngine;
use backend::models::domain::{EngineEvent, EngineRequest};
use backend::AppState;
use tokio::sync::{broadcast, mpsc};
use tower_http::cors::CorsLayer;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Non-secret config. Secret values in `.env` are a seed for Vault, not for this process.
    let _ = dotenvy::from_path(".env.defaults");
    let _ = dotenvy::from_path_override(".env");
    backend::secrets::scrub_process_env();

    env_logger::init();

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
    let host = std::env::var("HOST").unwrap_or_else(|_| "localhost".to_string());
    let port = std::env::var("PORT").unwrap_or_else(|_| "8888".to_string());
    let addr = format!("{}:{}", host, port);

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

    // ===============================
    // Create engine channels
    // ===============================
    let (engine_tx, engine_rx) = mpsc::channel::<EngineRequest>(100);
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000); // use event_tx to create more listeners

    // ===============================
    // Run matching engine
    // ===============================
    let engine = MatchingEngine::new(db.clone(), engine_rx, event_tx.clone());

    let strategy_db = db.clone();
    let strategy_tx = engine_tx.clone();
    tokio::spawn(async move {
        engine.run().await;
    });
    backend::strategy::spawn(strategy_db, strategy_tx);

    let metrics_addr =
        std::env::var("METRICS_ADDR").unwrap_or_else(|_| "127.0.0.1:9090".to_string());
    tokio::spawn(async move {
        if let Err(error) = backend::metrics::serve(&metrics_addr).await {
            log::error!("metrics server stopped: {error}");
        }
    });

    // ===============================
    // Create axum app
    // ===============================
    backend::custody::notify::follow(db.clone(), event_tx.clone());

    let rest = rest::create_rest();
    let ws = ws::create_ws();
    let ops = rest::create_ops();
    let books = backend::api::book_cache::BookCache::follow(&event_tx);
    let state = AppState {
        db: db.clone(),
        engine_tx,
        books: books.clone(),
        event_tx,
        api_key_limits: backend::auth::ApiKeyLimiter::new(),
    };

    let ops_addr = std::env::var("OPS_ADDR").unwrap_or_else(|_| "127.0.0.1:8002".to_string());
    if !backend::venue::is_internal() {
        let customer_port: u16 = port.parse().context("PORT is not a number")?;
        backend::boot::reject_ops_bind(
            &ops_addr,
            customer_port,
            backend::boot::prod_overlay_from_env(),
        )
        .map_err(anyhow::Error::msg)?;
        let pg_host = std::env::var("PG_HOST").unwrap_or_default();
        if let Err(error) =
            backend::boot::reject_pool_for_book(&pg_host, backend::boot::prod_overlay_from_env())
        {
            eprintln!("{error}");
            std::process::exit(1);
        }
        let scan_db = db.clone();
        let scan_books = books.clone();
        tokio::spawn(async move {
            backend::ops::run_surveillance(scan_db, scan_books).await;
        });
    }

    let app = Router::new()
        .merge(rest)
        .merge(ws)
        .with_state(state.clone())
        .layer(CorsLayer::permissive());
    let ops_app = ops.with_state(state).layer(CorsLayer::permissive());
    let ops_listener = tokio::net::TcpListener::bind(&ops_addr)
        .await
        .context(format!("Failed to bind ops to {ops_addr}"))?;
    tokio::spawn(async move {
        if let Err(error) = axum::serve(
            ops_listener,
            ops_app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        {
            log::error!("ops server stopped: {error}");
        }
    });
    println!("ops listening on http://{ops_addr}");

    // ===============================
    // Start server
    // ===============================
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .context(format!("Failed to bind to {}", addr))?;

    println!("\n🚀 Backend server running on http://{}", addr);
    println!("📖 OpenAPI docs: http://{}/api/docs", addr);
    println!("📋 OpenAPI spec: http://{}/api/openapi.json", addr);
    println!("\n💡 Tip: Run 'just db-init' to initialize markets and tokens\n");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .context("Server error")?;

    Ok(())
}
