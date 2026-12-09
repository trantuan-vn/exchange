use anyhow::Context;
use clickhouse::Client;
use std::env;

/// Create a ClickHouse client and initialize schema
/// If url is provided, it will be used instead of reading from environment
pub async fn create_client(
    url: Option<String>,
    auth: Option<(&str, &str)>,
) -> anyhow::Result<Client> {
    let clickhouse_url = url
        .or_else(|| env::var("CH_URL").ok())
        .context("CH_URL must be provided or set in environment")?;

    // Explicit auth comes from Vault. Env is only the test harness.
    let (user, password) = if let Some((user, password)) = auth {
        (user.to_string(), password.to_string())
    } else {
        (
            env::var("CH_USER").unwrap_or_else(|_| "default".to_string()),
            env::var("CH_PASSWORD").unwrap_or_else(|_| String::new()),
        )
    };

    let client = base_client(&clickhouse_url, &user, &password);

    // Create database if it doesn't exist
    log::info!("Creating ClickHouse database...");
    client
        .query("CREATE DATABASE IF NOT EXISTS exchange")
        .execute()
        .await
        .map_err(|err| {
            anyhow::anyhow!(
                "Failed to create ClickHouse database: {}",
                scrub(&password, &err.to_string())
            )
        })?;

    // Create client with database
    let client = base_client(&clickhouse_url, &user, &password).with_database("exchange");

    // Run schema initialization
    log::info!("Running ClickHouse schema initialization...");
    init_schema(&client)
        .await
        .map_err(|err| anyhow::anyhow!("{}", scrub(&password, &format!("{err:#}"))))?;
    log::info!("✅ ClickHouse schema initialization complete");

    Ok(client)
}

/// clickhouse-rs 0.14 only decodes LZ4 frames on `compress=1` responses.
/// ClickHouse 26.9+ defaults `network_compression_method` to ZSTD, so every
/// query fails with "decompression error: incorrect magic number".
fn scrub(password: &str, text: &str) -> String {
    let mut out = crate::secrets::scrub_url(text);
    if password.len() >= 4 {
        out = out.replace(password, "<redacted>");
    }
    out
}

fn base_client(url: &str, user: &str, password: &str) -> Client {
    let mut client = Client::default()
        .with_url(url)
        .with_user(user)
        .with_option("network_compression_method", "lz4");

    if !password.is_empty() {
        client = client.with_password(password);
    }

    client
}

/// Initialize ClickHouse schema (tables and materialized views)
async fn init_schema(client: &Client) -> anyhow::Result<()> {
    let schema = include_str!("schema.sql");

    // Split by statements and execute each
    for statement in schema.split(';') {
        // Remove comment lines and inline comments
        let cleaned: String = statement
            .lines()
            .filter_map(|line| {
                let trimmed = line.trim();
                // Skip empty lines and lines that start with --
                if trimmed.is_empty() || trimmed.starts_with("--") {
                    return None;
                }
                // Remove inline comments (everything after --)
                let without_inline_comment = if let Some(pos) = line.find("--") {
                    &line[..pos]
                } else {
                    line
                };
                Some(without_inline_comment)
            })
            .collect::<Vec<&str>>()
            .join("\n");

        let trimmed = cleaned.trim();
        if !trimmed.is_empty() {
            client
                .query(trimmed)
                .execute()
                .await
                .with_context(|| format!("Failed to execute: {}", trimmed))?;
        }
    }

    Ok(())
}
