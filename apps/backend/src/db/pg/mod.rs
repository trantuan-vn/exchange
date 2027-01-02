use anyhow::Context;
use sqlx::postgres::{PgConnection, PgPool, PgPoolOptions};
use std::env;

mod roles;

/// Create a PostgreSQL connection pool and run migrations.
/// If url is provided, it will be used instead of reading from environment.
pub async fn create_pool(url: Option<String>) -> anyhow::Result<PgPool> {
    let database_url = resolve_url(url)?;
    let admin = connect(&database_url, 5, false, false)
        .await
        .map_err(|err| anyhow::anyhow!("Failed to connect to PostgreSQL: {err}"))?;
    log::info!("Running PostgreSQL migrations...");
    sqlx::migrate!("./src/db/pg/migrations")
        .run(&admin)
        .await
        .context("Failed to run PostgreSQL migrations")?;
    roles::ensure(&admin)
        .await
        .context("Failed to ensure read-plane roles")?;
    log::info!("✅ PostgreSQL migrations complete");
    admin.close().await;
    connect(&database_url, 10, false, true).await
}

/// Read-only pool. Every connection runs as `replica_reader`, not the write role.
pub async fn create_history_pool(primary_url: &str) -> anyhow::Result<PgPool> {
    connect(&history_target(primary_url), 5, true, true).await
}

/// Pool that does not run migrations. Every session runs as `exchange_mpc`.
pub async fn connect_mpc(url: &str, max: u32) -> anyhow::Result<PgPool> {
    let timeout = statement_timeout().map(str::to_string);
    PgPoolOptions::new()
        .max_connections(max)
        .after_connect(move |conn, _| {
            let timeout = timeout.clone();
            Box::pin(async move {
                become_mpc(conn).await?;
                if let Some(timeout) = timeout.as_deref() {
                    sqlx::query(&format!("SET statement_timeout = '{timeout}'"))
                        .execute(&mut *conn)
                        .await?;
                }
                Ok(())
            })
        })
        .connect(url)
        .await
        .map_err(|err| {
            anyhow::anyhow!(
                "Failed to connect to PostgreSQL: {}",
                crate::secrets::scrub_url(&err.to_string())
            )
        })
}

/// Read-only sessions on the replica. No migrations and no write role.
pub async fn connect_reader(url: &str, max: u32) -> anyhow::Result<PgPool> {
    connect(url, max, true, true).await
}

pub fn resolve_url(url: Option<String>) -> anyhow::Result<String> {
    url.or_else(|| env::var("PG_URL").ok())
        .context("PG_URL must be provided or set in environment")
}

pub fn history_target(primary: &str) -> String {
    if let Ok(url) = env::var("PG_REPLICA_URL") {
        let url = url.trim();
        if !url.is_empty() {
            return url.to_string();
        }
    }
    if let Ok(host) = env::var("PG_REPLICA_HOST") {
        let host = host.trim();
        if !host.is_empty() {
            return replace_host(primary, host);
        }
    }
    primary.to_string()
}

fn replace_host(url: &str, host: &str) -> String {
    let Some((prefix, rest)) = url.rsplit_once('@') else {
        return url.to_string();
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return url.to_string();
    };
    let port = authority
        .rsplit_once(':')
        .map(|(_, port)| port)
        .unwrap_or("5432");
    format!("{prefix}@{host}:{port}/{path}")
}

fn statement_timeout() -> Option<&'static str> {
    match env::var("PG_STATEMENT_TIMEOUT").ok().as_deref() {
        Some("2s") => Some("2s"),
        Some("5s") => Some("5s"),
        _ => None,
    }
}

async fn connect(
    url: &str,
    max: u32,
    history: bool,
    apply_timeout: bool,
) -> anyhow::Result<PgPool> {
    let timeout = apply_timeout
        .then(statement_timeout)
        .flatten()
        .map(str::to_string);
    PgPoolOptions::new()
        .max_connections(max)
        .after_connect(move |conn, _| {
            let timeout = timeout.clone();
            Box::pin(async move {
                if history {
                    become_reader(conn).await?;
                }
                if let Some(timeout) = timeout.as_deref() {
                    sqlx::query(&format!("SET statement_timeout = '{timeout}'"))
                        .execute(&mut *conn)
                        .await?;
                }
                Ok(())
            })
        })
        .connect(url)
        .await
        .map_err(|err| {
            anyhow::anyhow!(
                "Failed to connect to PostgreSQL: {}",
                crate::secrets::scrub_url(&err.to_string())
            )
        })
}

async fn become_mpc(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    let user: String = sqlx::query_scalar("SELECT current_user")
        .fetch_one(&mut *conn)
        .await?;
    if user != "exchange_mpc" {
        if sqlx::query("SET SESSION AUTHORIZATION exchange_mpc")
            .execute(&mut *conn)
            .await
            .is_err()
        {
            sqlx::query("SET ROLE exchange_mpc")
                .execute(&mut *conn)
                .await?;
        }
    }
    sqlx::query("SET default_transaction_read_only = on")
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn become_reader(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    let user: String = sqlx::query_scalar("SELECT current_user")
        .fetch_one(&mut *conn)
        .await?;
    if user != "replica_reader" {
        if sqlx::query("SET SESSION AUTHORIZATION replica_reader")
            .execute(&mut *conn)
            .await
            .is_err()
        {
            sqlx::query("SET ROLE replica_reader")
                .execute(&mut *conn)
                .await?;
        }
    }
    sqlx::query("SET default_transaction_read_only = on")
        .execute(&mut *conn)
        .await?;
    Ok(())
}
