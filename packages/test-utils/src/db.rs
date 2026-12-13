use std::time::Duration;

use backend::db::Db;
use testcontainers::runners::AsyncRunner;
use testcontainers::ImageExt;
use testcontainers_modules::{clickhouse::ClickHouse, postgres::Postgres};

const CONTAINER_STARTUP: Duration = Duration::from_secs(180);

// ============================================================================
// Test Containers - Database Setup
// ============================================================================

/// Container handles for test databases
pub struct TestContainers {
    pub(crate) db: Db,
    pub(crate) postgres_url: String,
    pub(crate) clickhouse_url: String,
    pub(crate) _postgres_container: testcontainers::ContainerAsync<Postgres>,
    pub(crate) _clickhouse_container: testcontainers::ContainerAsync<ClickHouse>,
}

impl TestContainers {
    /// Set up test databases with containers
    ///
    /// This starts PostgreSQL and ClickHouse containers, sets environment variables,
    /// and uses Db::connect() to automatically run migrations.
    /// The containers will be cleaned up when dropped.
    pub async fn setup() -> anyhow::Result<Self> {
        // Start containers
        let postgres_container = Postgres::default()
            .with_startup_timeout(CONTAINER_STARTUP)
            .start()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to start PostgreSQL container: {}", e))?;

        let clickhouse_container = ClickHouse::default()
            .with_startup_timeout(CONTAINER_STARTUP)
            .start()
            .await
            .map_err(|e| anyhow::anyhow!("Failed to start ClickHouse container: {}", e))?;

        let postgres_port = postgres_container
            .get_host_port_ipv4(5432)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to get PostgreSQL port: {}", e))?;

        let clickhouse_port = clickhouse_container
            .get_host_port_ipv4(8123)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to get ClickHouse port: {}", e))?;

        // Build connection URLs
        let postgres_url = format!(
            "postgres://postgres:postgres@{}:{}/postgres",
            postgres_container.get_host().await.unwrap(),
            postgres_port
        );

        let clickhouse_url = format!(
            "http://{}:{}",
            clickhouse_container.get_host().await.unwrap(),
            clickhouse_port
        );

        // Connect with explicit URLs to avoid conflicts in parallel tests
        let db = Db::connect_with_urls(Some(postgres_url.clone()), Some(clickhouse_url.clone()))
            .await
            .map_err(|e| anyhow::anyhow!("Failed to connect to databases: {:#}", e))?;

        // Phase A–E fixtures predate the customer cap. A minimum lot at a $50,000 price is
        // already above the seeded 100_000_000 quote atoms, and later orders sit more than
        // 5% from the last trade. Loosen both venues here so those suites still pass.
        // `RISK-*` puts the `internal` seed back before it asserts.
        sqlx::query(
            "UPDATE venue_risk_caps SET
                max_order_quote = 1000000000000000000000000000000,
                max_open_orders = 1000000,
                max_orders_per_minute = 1000000,
                max_daily_loss_quote = 1000000000000000000000000000000,
                price_band_bps = 2000000000
             WHERE venue_id IN ('internal', 'vn')",
        )
        .execute(&db.postgres)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to loosen test risk caps: {e}"))?;

        Ok(TestContainers {
            db,
            postgres_url,
            clickhouse_url,
            _postgres_container: postgres_container,
            _clickhouse_container: clickhouse_container,
        })
    }

    /// Get a clone of the database connection
    pub fn db_clone(&self) -> Db {
        self.db.clone()
    }
}

// ============================================================================
// Test Database - Wrapper with Direct DB Access
// ============================================================================

/// Test database wrapper
///
/// Provides access to the database for backend tests that need to verify internal state.
/// For e2e tests, prefer using HTTP API helpers instead.
#[allow(dead_code)]
pub struct TestDb {
    pub db: Db,
    pub postgres_url: String,
    pub clickhouse_url: String,
    _containers: TestContainers,
}

#[allow(dead_code)]
impl TestDb {
    /// Set up test databases with containers
    pub async fn setup() -> anyhow::Result<Self> {
        let containers = TestContainers::setup().await?;
        let db = containers.db_clone();
        let postgres_url = containers.postgres_url.clone();
        let clickhouse_url = containers.clickhouse_url.clone();

        Ok(TestDb {
            db,
            postgres_url,
            clickhouse_url,
            _containers: containers,
        })
    }
}
