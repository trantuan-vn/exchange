pub mod api;
pub mod assurance;
pub mod auth;
pub mod boot;
mod command_port;
pub mod config;
pub mod custody;
pub mod db;
pub mod edge;
pub mod engine;
pub mod errors;
pub mod fault;
pub mod fiat;
pub(crate) mod hsm;
pub mod ingest;
pub mod kms;
pub mod kyc;
pub mod ledger;
pub mod metrics;
pub mod models;
pub mod ops;
pub mod passkey;
pub mod process;
pub mod secrets;
pub mod strategy;
pub mod utils;
pub mod venue;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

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
    /// edge-ws sets this from `preStop` so readiness fails and new sockets stop.
    pub draining: Arc<AtomicBool>,
    /// Sequencer command port is open only while this is true.
    pub accepting: Arc<AtomicBool>,
    /// Set on edge-api. Empty on the all-in-one process, which keeps the local book.
    pub sequencer_url: Option<String>,
    /// edge-ws drops readiness at the hard connection cap from scale-policy.
    pub shed_ws_readiness: bool,
}

impl AppState {
    pub fn local(
        db: db::Db,
        engine_tx: mpsc::Sender<EngineRequest>,
        event_tx: broadcast::Sender<EngineEvent>,
        books: api::book_cache::BookCache,
    ) -> Self {
        Self {
            db,
            engine_tx,
            event_tx,
            books,
            api_key_limits: auth::ApiKeyLimiter::new(),
            draining: Arc::new(AtomicBool::new(false)),
            accepting: Arc::new(AtomicBool::new(true)),
            sequencer_url: None,
            shed_ws_readiness: false,
        }
    }
}
