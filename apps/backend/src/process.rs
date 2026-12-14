//! One binary, one role per process. Local and CI keep `all`.

use std::net::SocketAddr;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use anyhow::Context;
use axum::extract::{ConnectInfo, State};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use tokio::sync::{broadcast, mpsc};
use tower_http::cors::CorsLayer;

use crate::api::rest;
use crate::api::ws;
use crate::engine::{fence, MatchingEngine};
use crate::models::domain::{EngineEvent, EngineRequest};
use crate::AppState;

pub async fn run(db: crate::db::Db) -> anyhow::Result<()> {
    let role = std::env::args().nth(1).unwrap_or_else(|| "all".to_string());
    spawn_metrics();
    match role.as_str() {
        "all" => run_all(db).await,
        "sequencer" => run_sequencer(db).await,
        "edge-api" => run_edge_api(db).await,
        "edge-ws" => run_edge_ws(db).await,
        "ops" => run_ops(db).await,
        "strategy" => run_strategy(db).await,
        "surveillance" => run_surveillance_role(db).await,
        "ingest" => crate::ingest::run(db).await,
        "promote" => promote(&db).await,
        other => anyhow::bail!("unknown process role {other}"),
    }
}

fn spawn_metrics() {
    let metrics_addr =
        std::env::var("METRICS_ADDR").unwrap_or_else(|_| "127.0.0.1:9090".to_string());
    tokio::spawn(async move {
        if let Err(error) = crate::metrics::serve(&metrics_addr).await {
            log::error!("metrics server stopped: {error}");
        }
    });
}

async fn run_all(db: crate::db::Db) -> anyhow::Result<()> {
    let (engine_tx, engine_rx) = mpsc::channel::<EngineRequest>(100);
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000);
    let engine = MatchingEngine::new(db.clone(), engine_rx, event_tx.clone());
    let strategy_db = db.clone();
    let strategy_tx = engine_tx.clone();
    tokio::spawn(async move {
        engine.run().await;
    });
    crate::strategy::spawn(strategy_db, strategy_tx);
    let ingest_db = db.clone();
    tokio::spawn(async move {
        if let Err(error) = crate::ingest::run(ingest_db).await {
            log::error!("clickhouse ingest stopped: {error}");
        }
    });
    crate::custody::notify::follow(db.clone(), event_tx.clone());
    let books = crate::api::book_cache::BookCache::follow(&event_tx);
    if !crate::venue::is_internal() {
        reject_customer_ports()?;
        let scan_db = db.clone();
        let scan_books = books.clone();
        tokio::spawn(async move {
            crate::ops::run_surveillance(scan_db, scan_books).await;
        });
    }
    let mut state = AppState::local(db, engine_tx, event_tx, books);
    state.api_key_limits = crate::auth::ApiKeyLimiter::from_env().await;
    let ops_state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = serve_ops(ops_state).await {
            log::error!("ops server stopped: {error}");
        }
    });
    serve_customer(state, true).await
}

async fn run_sequencer(db: crate::db::Db) -> anyhow::Result<()> {
    if !crate::command_port::server_certs_ready() {
        anyhow::bail!(
            "sequencer command port requires SEQUENCER_TLS_CERT, SEQUENCER_TLS_KEY, and SEQUENCER_TLS_CLIENT_CA"
        );
    }
    reject_book_pool()?;
    let accepting = Arc::new(AtomicBool::new(false));
    let (engine_tx, engine_rx) = mpsc::channel::<EngineRequest>(100);
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000);
    let engine = MatchingEngine::with_options(
        db.clone(),
        engine_rx,
        event_tx.clone(),
        crate::engine::EngineOptions {
            accepting: Arc::clone(&accepting),
            ..crate::engine::EngineOptions::default()
        },
    );
    tokio::spawn(async move {
        engine.run().await;
    });
    let books = crate::api::book_cache::BookCache::follow(&event_tx);
    let state = AppState {
        accepting: Arc::clone(&accepting),
        ..AppState::local(db, engine_tx, event_tx, books)
    };
    let ready = ready_addr();
    let command = command_addr();
    let ready_flag = Arc::clone(&accepting);
    tokio::spawn(async move {
        if let Err(error) = serve_ready(ready, ready_flag).await {
            log::error!("ready server stopped: {error}");
        }
    });
    crate::command_port::serve(command, accepting, state).await
}

async fn run_edge_api(db: crate::db::Db) -> anyhow::Result<()> {
    let url = std::env::var("SEQUENCER_URL").context("SEQUENCER_URL is required for edge-api")?;
    if crate::boot::prod_overlay_from_env() {
        let host = std::env::var("PG_HOST").unwrap_or_default();
        if !host.to_ascii_lowercase().contains("pool") {
            anyhow::bail!("edge-api must use the transaction pool");
        }
        if !client_certs_ready() {
            anyhow::bail!(
                "edge-api requires EDGE_CLIENT_CERT, EDGE_CLIENT_KEY, and SEQUENCER_TLS_CA"
            );
        }
    }
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000);
    let follow = event_tx.clone();
    tokio::spawn(async move {
        crate::engine::bus::follow(follow).await;
    });
    let (engine_tx, engine_rx) = mpsc::channel::<EngineRequest>(100);
    let door_db = db.clone();
    let door_url = url.clone();
    tokio::spawn(async move {
        crate::edge::drive(door_db, door_url, engine_rx).await;
    });
    let books = crate::api::book_cache::BookCache::follow(&event_tx);
    let mut state = AppState::local(db.clone(), engine_tx, event_tx, books);
    state.api_key_limits = crate::auth::ApiKeyLimiter::from_env().await;
    state.sequencer_url = Some(url);
    let door = state.clone();
    tokio::spawn(async move {
        if let Err(error) = serve_strategy_door(door).await {
            log::error!("strategy door stopped: {error}");
        }
    });
    serve_customer(state, false).await
}

async fn run_edge_ws(db: crate::db::Db) -> anyhow::Result<()> {
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000);
    let follow = event_tx.clone();
    tokio::spawn(async move {
        crate::engine::bus::follow(follow).await;
    });
    crate::custody::notify::follow(db.clone(), event_tx.clone());
    let (engine_tx, _engine_rx) = mpsc::channel::<EngineRequest>(1);
    let books = crate::api::book_cache::BookCache::follow(&event_tx);
    let mut state = AppState::local(db, engine_tx, event_tx, books);
    state.shed_ws_readiness = true;
    let drain = state.clone();
    let app = Router::new()
        .merge(ws::create_ws())
        .route(
            "/api/health",
            axum::routing::get(rest::health::health_check),
        )
        .route("/internal/drain", post(drain_socket))
        .with_state(drain)
        .layer(CorsLayer::permissive());
    bind_customer(app).await
}

async fn drain_socket(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    State(state): State<AppState>,
) -> axum::http::StatusCode {
    if !addr.ip().is_loopback() {
        return axum::http::StatusCode::FORBIDDEN;
    }
    state
        .draining
        .store(true, std::sync::atomic::Ordering::SeqCst);
    axum::http::StatusCode::OK
}

async fn run_ops(db: crate::db::Db) -> anyhow::Result<()> {
    reject_customer_ports()?;
    let url = std::env::var("EDGE_DOOR_URL")
        .unwrap_or_else(|_| "http://edge-api:9102/internal/strategy/commands".to_string());
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000);
    let (engine_tx, engine_rx) = mpsc::channel::<EngineRequest>(100);
    let door_db = db.clone();
    tokio::spawn(async move {
        crate::edge::drive(door_db, url, engine_rx).await;
    });
    let books = crate::api::book_cache::BookCache::follow(&event_tx);
    let state = AppState::local(db, engine_tx, event_tx, books);
    serve_ops(state).await
}

async fn run_strategy(db: crate::db::Db) -> anyhow::Result<()> {
    let url = std::env::var("EDGE_DOOR_URL")
        .unwrap_or_else(|_| "http://edge-api:9102/internal/strategy/commands".to_string());
    let (engine_tx, engine_rx) = mpsc::channel::<EngineRequest>(100);
    let door_db = db.clone();
    tokio::spawn(async move {
        crate::edge::drive(door_db, url, engine_rx).await;
    });
    crate::strategy::spawn(db, engine_tx);
    std::future::pending::<()>().await;
    Ok(())
}

async fn run_surveillance_role(db: crate::db::Db) -> anyhow::Result<()> {
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000);
    let follow = event_tx.clone();
    tokio::spawn(async move {
        crate::engine::bus::follow(follow).await;
    });
    let books = crate::api::book_cache::BookCache::follow(&event_tx);
    crate::ops::run_surveillance(db, books).await;
    Ok(())
}

async fn promote(db: &crate::db::Db) -> anyhow::Result<()> {
    let holder = std::env::var("PROMOTE_HOLDER").context("PROMOTE_HOLDER is required")?;
    let seen: i64 = std::env::var("PROMOTE_SEEN")
        .context("PROMOTE_SEEN is required")?
        .parse()
        .context("PROMOTE_SEEN is not an integer")?;
    let epoch = fence::promote(&db.postgres, &holder, seen)
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let Some(epoch) = epoch else {
        anyhow::bail!("promote did not move the epoch");
    };
    println!("promoted {epoch}");
    Ok(())
}

fn reject_book_pool() -> anyhow::Result<()> {
    if crate::venue::is_internal() {
        return Ok(());
    }
    let host = std::env::var("PG_HOST").unwrap_or_default();
    crate::boot::reject_pool_for_book(&host, crate::boot::prod_overlay_from_env())
        .map_err(anyhow::Error::msg)
}

fn reject_customer_ports() -> anyhow::Result<()> {
    if crate::venue::is_internal() {
        return Ok(());
    }
    let port = std::env::var("PORT").unwrap_or_else(|_| "8888".to_string());
    let customer_port: u16 = port.parse().context("PORT is not a number")?;
    let ops_addr = std::env::var("OPS_ADDR").unwrap_or_else(|_| "127.0.0.1:8002".to_string());
    crate::boot::reject_ops_bind(
        &ops_addr,
        customer_port,
        crate::boot::prod_overlay_from_env(),
    )
    .map_err(anyhow::Error::msg)?;
    reject_book_pool()
}

fn client_certs_ready() -> bool {
    ["EDGE_CLIENT_CERT", "EDGE_CLIENT_KEY", "SEQUENCER_TLS_CA"]
        .into_iter()
        .all(|key| {
            std::env::var(key)
                .ok()
                .is_some_and(|path| std::path::Path::new(&path).is_file())
        })
}

async fn serve_customer(state: AppState, with_ws: bool) -> anyhow::Result<()> {
    let mut app = rest::create_rest().with_state(state.clone());
    if with_ws {
        app = app.merge(ws::create_ws().with_state(state));
    }
    let app = app.layer(CorsLayer::permissive());
    bind_customer(app).await
}

async fn bind_customer(app: Router) -> anyhow::Result<()> {
    let host = std::env::var("HOST").unwrap_or_else(|_| "localhost".to_string());
    let port = std::env::var("PORT").unwrap_or_else(|_| "8888".to_string());
    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("Failed to bind to {addr}"))?;
    println!("\n🚀 Backend server running on http://{addr}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .context("Server error")?;
    Ok(())
}

async fn serve_ops(state: AppState) -> anyhow::Result<()> {
    let ops_addr = std::env::var("OPS_ADDR").unwrap_or_else(|_| "127.0.0.1:8002".to_string());
    let ops_app = rest::create_ops()
        .with_state(state)
        .layer(CorsLayer::permissive());
    let ops_listener = tokio::net::TcpListener::bind(&ops_addr)
        .await
        .with_context(|| format!("Failed to bind ops to {ops_addr}"))?;
    println!("ops listening on http://{ops_addr}");
    axum::serve(
        ops_listener,
        ops_app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .context("ops server error")?;
    Ok(())
}

async fn serve_strategy_door(state: AppState) -> anyhow::Result<()> {
    let addr = std::env::var("STRATEGY_DOOR_ADDR").unwrap_or_else(|_| "0.0.0.0:9102".to_string());
    let app = Router::new()
        .route("/internal/strategy/commands", post(strategy_door))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn strategy_door(
    State(state): State<AppState>,
    Json(body): Json<serde_json::Value>,
) -> axum::response::Response {
    let Some(url) = state.sequencer_url.clone() else {
        return crate::errors::ExchangeError::Internal("sequencer url is not set".into())
            .into_response();
    };
    match crate::edge::forward_to_customer(&state.db, &url, &body).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    }
}

async fn serve_ready(addr: SocketAddr, accepting: Arc<AtomicBool>) -> anyhow::Result<()> {
    let app = Router::new()
        .route("/ready", axum::routing::get(ready))
        .route("/live", axum::routing::get(|| async { "live\n" }))
        .with_state(accepting);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn ready(State(accepting): State<Arc<AtomicBool>>) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    if accepting.load(std::sync::atomic::Ordering::SeqCst) {
        (StatusCode::OK, "holder\n").into_response()
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "standby\n").into_response()
    }
}

fn ready_addr() -> SocketAddr {
    std::env::var("READY_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:9100".to_string())
        .parse()
        .unwrap_or(SocketAddr::from(([0, 0, 0, 0], 9100)))
}

fn command_addr() -> SocketAddr {
    std::env::var("COMMAND_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:9101".to_string())
        .parse()
        .unwrap_or(SocketAddr::from(([0, 0, 0, 0], 9101)))
}
