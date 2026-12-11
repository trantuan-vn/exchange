// Database connection modules
pub mod ch;
pub mod pg;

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
    pub clickhouse: Client,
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
        let postgres = pg::create_pool(pg_url)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create PostgreSQL pool: {e:#}"))?;

        let clickhouse = ch::create_client(ch_url, None)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create ClickHouse client: {}", e))?;

        Ok(Self {
            postgres,
            clickhouse,
        })
    }

    /// Connect with credentials already read from Vault. ClickHouse is omitted when the
    /// workload has no policy for it.
    pub async fn connect_material(material: &crate::secrets::Material) -> anyhow::Result<Self> {
        let postgres = pg::create_pool(Some(material.postgres_url()))
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create PostgreSQL pool: {e:#}"))?;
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
        Ok(Self {
            postgres,
            clickhouse,
        })
    }

    /// PostgreSQL only, for staff CLIs. The ClickHouse handle is unconnected and must not be used.
    pub async fn connect_postgres_only(pg_url: Option<String>) -> anyhow::Result<Self> {
        let postgres = pg::create_pool(pg_url)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to create PostgreSQL pool: {e:#}"))?;
        Ok(Self {
            postgres,
            clickhouse: Client::default(),
        })
    }

    /// Begin a new database transaction
    pub async fn begin_transaction(&self) -> crate::errors::Result<Transaction<'_, Postgres>> {
        Ok(self.postgres.begin().await?)
    }
}
