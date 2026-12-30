use anyhow::{bail, Context, Result};
use backend::config::Config;
use backend::db::Db;
use backend::venue;

/// On `vn`, every pair must quote in `VND` (0 decimals) and declare its investor scope.
/// Checked for the whole file before anything is written.
fn check_vn_config(config: &Config) -> Result<()> {
    match config.tokens.iter().find(|token| token.ticker == "VND") {
        Some(token) if token.decimals == 0 => {}
        Some(token) => bail!(
            "VENUE_ID=vn requires token VND with 0 decimals, found {}",
            token.decimals
        ),
        None => bail!("VENUE_ID=vn requires token VND with 0 decimals in config.toml"),
    }
    for market in &config.markets {
        let market_id = format!("{}/{}", market.base_ticker, market.quote_ticker);
        if market.quote_ticker != "VND" {
            bail!("VENUE_ID=vn: market {market_id} must quote in VND");
        }
        if market.base_ticker == "VND" {
            bail!("VENUE_ID=vn: market {market_id} cannot use VND as base");
        }
        if market.investor_scope.is_none() {
            bail!("VENUE_ID=vn: market {market_id} must set investor_scope");
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::from_path(".env.defaults");
    let _ = dotenvy::from_path_override(".env");
    backend::secrets::scrub_process_env();

    env_logger::init();

    println!("🚀 Initializing Exchange...\n");

    // Load backend configuration
    let config = Config::load().context("Failed to load config.toml")?;

    println!("🏛️  Venue: {}", venue::id());
    if venue::is_vn() {
        check_vn_config(&config)?;
    } else if !venue::is_internal() {
        bail!("VENUE_ID must be internal or vn, got {}", venue::id());
    }

    let material = backend::secrets::open(backend::secrets::Workload::Init).await?;
    let db = Db::connect_material(&material)
        .await
        .context("Failed to connect to database")?;
    log::info!("✅ Connected to databases");

    // Create tokens
    println!("📦 Creating tokens...");
    for token_config in &config.tokens {
        if db
            .catalog_staff_managed("token", &token_config.ticker)
            .await?
        {
            println!(
                "  ⊙ Token {} was edited or removed by staff, skipped",
                token_config.ticker
            );
            continue;
        }
        match db
            .create_token(
                token_config.ticker.clone(),
                token_config.decimals,
                token_config.name.clone(),
            )
            .await
        {
            Ok(_) => println!(
                "  ✓ Created token: {} ({}, {} decimals)",
                token_config.ticker, token_config.name, token_config.decimals
            ),
            Err(e) => {
                // Token might already exist, that's ok
                log::debug!(
                    "Token {} already exists or error: {}",
                    token_config.ticker,
                    e
                );
                println!("  ⊙ Token {} already exists", token_config.ticker);
            }
        }
    }

    // Create markets
    println!("\n🏪 Creating markets...");
    for market_config in &config.markets {
        let market_id = format!(
            "{}/{}",
            market_config.base_ticker, market_config.quote_ticker
        );
        if db.catalog_staff_managed("market", &market_id).await? {
            println!("  ⊙ Market {market_id} was edited or removed by staff, skipped");
            continue;
        }

        // Parse string values to u128
        let tick_size = market_config
            .tick_size
            .parse::<u128>()
            .context("Invalid tick_size")?;
        let lot_size = market_config
            .lot_size
            .parse::<u128>()
            .context("Invalid lot_size")?;
        let min_size = market_config
            .min_size
            .parse::<u128>()
            .context("Invalid min_size")?;

        match db
            .create_market(
                market_config.base_ticker.clone(),
                market_config.quote_ticker.clone(),
                tick_size,
                lot_size,
                min_size,
                market_config.maker_fee_bps,
                market_config.taker_fee_bps,
                market_config.max_slippage_bps,
                market_config.investor_scope,
            )
            .await
        {
            Ok(_) => println!(
                "  ✓ Created market: {} (tick: {}, lot: {}, min: {})",
                market_id, tick_size, lot_size, min_size
            ),
            Err(e) => {
                log::debug!("Market {} already exists or error: {}", market_id, e);
                println!("  ⊙ Market {} already exists", market_id);
            }
        }
    }

    if venue::is_vn() {
        sqlx::query("SELECT venue_seal_bootstrap_vn()")
            .execute(&db.postgres)
            .await
            .context("seal the Vietnam book")?;
        println!("Sealed venue vn");
    }

    println!("\n✨ Backend initialization complete!");
    println!("🚀 Start the backend: just backend");
    println!("🤖 Start the bots: just bots (bots will fund themselves)");

    Ok(())
}
