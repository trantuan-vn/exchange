//! Child process used by the kill-and-restart tests.
//! Reads PG_URL, CH_URL, PORT, and ENGINE_FAULT, then serves until the fault fires.

use std::net::SocketAddr;

use axum::Router;
use backend::api::book_cache::BookCache;
use backend::api::{rest, ws};
use backend::db::Db;
use backend::engine::MatchingEngine;
use backend::models::domain::{EngineEvent, EngineRequest};
use backend::AppState;
use tokio::sync::{broadcast, mpsc};
use tower_http::cors::CorsLayer;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    env_logger::init();
    let db = Db::connect().await?;
    let (engine_tx, engine_rx) = mpsc::channel::<EngineRequest>(100);
    let (event_tx, _) = broadcast::channel::<EngineEvent>(1000);
    let engine = MatchingEngine::new(db.clone(), engine_rx, event_tx.clone());
    let strategy_db = db.clone();
    let strategy_tx = engine_tx.clone();
    tokio::spawn(async move {
        engine.run().await;
    });
    backend::strategy::spawn(strategy_db, strategy_tx);

    let books = BookCache::follow(&event_tx);
    let app = Router::new()
        .merge(rest::create_rest())
        .merge(ws::create_ws())
        .with_state(AppState {
            db,
            engine_tx,
            event_tx,
            books,
            api_key_limits: backend::auth::ApiKeyLimiter::new(),
        })
        .layer(CorsLayer::permissive());

    let port: u16 = std::env::var("PORT")
        .unwrap_or_else(|_| "0".into())
        .parse()?;
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port))).await?;
    println!("READY {}", listener.local_addr()?);
    use std::io::Write;
    let _ = std::io::stdout().flush();
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
