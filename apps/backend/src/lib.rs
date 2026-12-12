pub mod api;
pub mod assurance;
pub mod auth;
pub mod boot;
pub mod config;
pub mod custody;
pub mod db;
pub mod engine;
pub mod errors;
pub mod fault;
pub mod fiat;
pub(crate) mod hsm;
pub mod kms;
pub mod kyc;
pub mod ledger;
pub mod metrics;
pub mod models;
pub mod ops;
pub mod passkey;
pub mod secrets;
pub mod strategy;
pub mod utils;
pub mod venue;

use tokio::sync::{broadcast, mpsc};

use crate::models::domain::{EngineEvent, EngineRequest};

/// Application state shared across all handlers
#[derive(Clone)]
pub struct AppState {
    pub db: db::Db,
    pub engine_tx: mpsc::Sender<EngineRequest>,
    pub event_tx: broadcast::Sender<EngineEvent>,
    /// Broadcast book snapshots read by `POST /api/preview`.
    pub books: api::book_cache::BookCache,
    /// In-memory API key counters. Account gates stay in the engine.
    pub api_key_limits: auth::ApiKeyLimiter,
}
