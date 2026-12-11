use crate::db::TestDb;
use crate::engine::TestEngine;
use axum::Router;
use backend::api::{rest, ws};
use backend::db::Db;
use backend::AppState;
use tower_http::cors::CorsLayer;

/// Handle to a running test server
///
/// Provides both simple URL-based testing (for SDK) and internal access to DB/engine (for backend tests)
#[allow(dead_code)]
pub struct TestServer {
    pub base_url: String,
    pub ws_url: String,
    /// Alias for base_url for backwards compatibility with backend tests
    pub address: String,
    pub ops_url: String,
    pub test_db: TestDb,
    pub test_engine: TestEngine,
    _shutdown_tx: tokio::sync::oneshot::Sender<()>,
    _ops_shutdown: tokio::sync::oneshot::Sender<()>,
}

#[allow(dead_code)]
impl TestServer {
    /// Start a test HTTP server on a random available port
    ///
    /// This spawns:
    /// - PostgreSQL and ClickHouse containers
    /// - Matching engine
    /// - Axum HTTP server with REST + WebSocket routes
    ///
    /// The server runs in the background and will shutdown when dropped.
    pub async fn start() -> anyhow::Result<Self> {
        Self::boot(rest::create_rest()).await
    }

    /// Customer router without the faucet, plus the staff router. `DAY-1` uses this.
    pub async fn start_day() -> anyhow::Result<Self> {
        Self::boot(rest::create_customer()).await
    }

    async fn boot(rest: Router<AppState>) -> anyhow::Result<Self> {
        let test_db = TestDb::setup().await?;
        let test_engine = TestEngine::new_with_users(&test_db, false).await;

        backend::strategy::spawn(test_engine.db.clone(), test_engine.engine_tx.clone());
        let ws = ws::create_ws();
        let event_tx = test_engine.event_tx();
        backend::custody::notify::follow(test_engine.db.clone(), event_tx.clone());
        let state = AppState {
            db: test_engine.db.clone(),
            engine_tx: test_engine.engine_tx.clone(),
            books: backend::api::book_cache::BookCache::follow(&event_tx),
            event_tx,
            api_key_limits: backend::auth::ApiKeyLimiter::new(),
        };
        let app = Router::new()
            .merge(rest)
            .merge(ws)
            .with_state(state.clone())
            .layer(CorsLayer::permissive());
        let ops = rest::create_ops()
            .with_state(state)
            .layer(CorsLayer::permissive());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| anyhow::anyhow!("Failed to bind test server: {}", e))?;
        let addr = listener
            .local_addr()
            .map_err(|e| anyhow::anyhow!("Failed to get local address: {}", e))?;
        let ops_listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| anyhow::anyhow!("Failed to bind ops server: {}", e))?;
        let ops_addr = ops_listener
            .local_addr()
            .map_err(|e| anyhow::anyhow!("Failed to get ops address: {}", e))?;

        let base_url = format!("http://{}", addr);
        let ws_url = format!("ws://{}/ws", addr);
        let ops_url = format!("http://{ops_addr}");

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let (ops_shutdown, ops_rx) = tokio::sync::oneshot::channel::<()>();

        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async {
                shutdown_rx.await.ok();
            })
            .await
            .expect("Server failed to start");
        });
        tokio::spawn(async move {
            axum::serve(
                ops_listener,
                ops.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async {
                ops_rx.await.ok();
            })
            .await
            .expect("Ops server failed to start");
        });

        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

        Ok(Self {
            base_url: base_url.clone(),
            ws_url,
            address: base_url,
            ops_url,
            test_db,
            test_engine,
            _shutdown_tx: shutdown_tx,
            _ops_shutdown: ops_shutdown,
        })
    }

    // ============================================================================
    // URL Builders - Use these with raw reqwest/tokio-tungstenite in tests
    // ============================================================================

    /// Build full HTTP URL for a path
    ///
    /// # Example
    /// ```no_run
    /// # use exchange_test_utils::TestServer;
    /// # async fn example(server: &TestServer) -> Result<(), Box<dyn std::error::Error>> {
    /// let url = server.url("/api/health");
    /// let response = reqwest::get(&url).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    // ============================================================================
    // Database Access - Backend tests can access internals
    // ============================================================================

    /// Get reference to database connection for direct DB operations in tests
    pub fn db(&self) -> &Db {
        &self.test_db.db
    }

    /// Get reference to test engine for engine operations in tests
    pub fn engine(&self) -> &TestEngine {
        &self.test_engine
    }
}
