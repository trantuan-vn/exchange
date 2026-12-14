// Database connection modules
pub mod ch;
pub mod pg;

mod session_cache;

pub mod accounts;
pub mod api_keys;
pub mod backtests;
pub mod balances;
pub mod bots;
pub mod candles;
pub mod devices;
pub mod events;
pub mod fees;
pub mod kyc;
pub mod ledger;
pub mod markets;
pub mod orders;
pub mod passkeys;
pub mod risk;
pub mod sessions;
pub mod tax;
pub mod tokens;
pub mod trades;

pub use accounts::account_id_for;

// Re-export common types
pub use clickhouse::Client;
pub use sqlx::postgres::{PgPool, Postgres};
pub use sqlx::Transaction;

/// Main database handle with connections to both databases
#[derive(Clone)]
pub struct Db {
    pub postgres: PgPool,
    /// History and market-list reads. Connections run as `replica_reader`.
    pub replica: PgPool,
    pub clickhouse: Client,
    sessions: session_cache::SessionGate,
}

impl Db {
    /// Create a new Db instance with connections to both databases
    /// Uses environment variables PG_URL and CH_URL
    pub async fn connect() -> anyhow::Result<Self> {
        Self::connect_with_urls(None, None).await
    }

    /// Create a new Db instance with explicit URLs
    /// Useful for testing to avoid environment variable conflicts
    pub async fn connect_with_urls(
        pg_url: Option<String>,
        ch_url: Option<String>,
    ) -> anyhow::Result<Self> {
        let primary_url = pg::resolve_url(pg_url)?;
        let postgres = pg::create_pool(Some(primary_url.clone()))
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create PostgreSQL pool: {e:#}"))?;
        let replica = pg::create_history_pool(&primary_url)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create history pool: {e:#}"))?;

        let clickhouse = ch::create_client(ch_url, None)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create ClickHouse client: {}", e))?;

        Self::finish(postgres, replica, clickhouse).await
    }

    /// Connect with credentials already read from Vault. ClickHouse is omitted when the
    /// workload has no policy for it.
    pub async fn connect_material(material: &crate::secrets::Material) -> anyhow::Result<Self> {
        let primary_url = material.postgres_url();
        let postgres = pg::create_pool(Some(primary_url.clone()))
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create PostgreSQL pool: {e:#}"))?;
        let replica = pg::create_history_pool(&primary_url)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create history pool: {e:#}"))?;
        let clickhouse = if let Some(ch) = material.clickhouse() {
            ch::create_client(
                Some(ch.url.clone()),
                Some((ch.user.as_str(), ch.password.expose())),
            )
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create ClickHouse client: {e:#}"))?
        } else {
            Client::default()
        };
        Self::finish(postgres, replica, clickhouse).await
    }

    /// Replica sessions only. `edge-ws` uses this so it never opens the primary write role,
    /// never runs migrations, and never creates a ClickHouse database.
    pub async fn connect_replica_only(material: &crate::secrets::Material) -> anyhow::Result<Self> {
        let reader_url = pg::history_target(&material.postgres_url());
        let postgres = pg::connect_reader(&reader_url, 10)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create replica pool: {e:#}"))?;
        let replica = pg::connect_reader(&reader_url, 5)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create replica pool: {e:#}"))?;
        Self::finish(postgres, replica, Client::default()).await
    }

    /// PostgreSQL only, for staff CLIs. The ClickHouse handle is unconnected and must not be used.
    pub async fn connect_postgres_only(pg_url: Option<String>) -> anyhow::Result<Self> {
        let primary_url = pg::resolve_url(pg_url)?;
        let postgres = pg::create_pool(Some(primary_url.clone()))
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create PostgreSQL pool: {e:#}"))?;
        let replica = pg::create_history_pool(&primary_url)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create history pool: {e:#}"))?;
        Self::finish(postgres, replica, Client::default()).await
    }

    async fn finish(postgres: PgPool, replica: PgPool, clickhouse: Client) -> anyhow::Result<Self> {
        let sessions = session_cache::SessionGate::new();
        if let Ok(url) = std::env::var("REDIS_URL") {
            let url = url.trim();
            if !url.is_empty() {
                sessions.attach_redis(url).await;
            }
        }
        Ok(Self {
            postgres,
            replica,
            clickhouse,
            sessions,
        })
    }

    /// Role that serves order history, trade history, statements, and the market list.
    pub async fn history_role(&self) -> crate::errors::Result<String> {
        let role = sqlx::query_scalar("SELECT current_user")
            .fetch_one(&self.replica)
            .await?;
        Ok(role)
    }

    /// Primary session lookups. Concurrent misses of one hash share a single increment.
    pub fn session_primary_reads(&self) -> u64 {
        self.sessions.primary_reads()
    }

    /// Begin a new database transaction
    pub async fn begin_transaction(&self) -> crate::errors::Result<Transaction<'_, Postgres>> {
        Ok(self.postgres.begin().await?)
    }
}
