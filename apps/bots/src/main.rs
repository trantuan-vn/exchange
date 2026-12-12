mod config;
mod markets;
mod utils;

use anyhow::{Context, Result};
use config::Config;
use exchange_sdk::ExchangeClient;
use markets::bp_usdc::{LmsrConfig, LmsrMarketMakerBot, SyntheticTraderBot, SyntheticTraderConfig};
use markets::btc_usdc::{
    OrderbookMirrorBot, OrderbookMirrorConfig, TradeMirrorBot, TradeMirrorConfig,
};
use std::collections::HashSet;
use tracing::{info, warn, Level};
use tracing_subscriber::FmtSubscriber;

#[tokio::main]
async fn main() -> Result<()> {
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    info!("🤖 Starting Exchange Bots");

    let config = Config::load().context("Failed to load apps/bots/config.toml")?;

    let exchange_url =
        std::env::var("EXCHANGE_URL").unwrap_or_else(|_| config.exchange.url.clone());
    let venue_id = std::env::var("VENUE_ID").unwrap_or_else(|_| "internal".to_string());

    info!("📡 Exchange URL: {}", exchange_url);
    info!("🏛️ Venue ID: {}", venue_id);

    let config_text = std::fs::read_to_string(config::Config::path()).unwrap_or_default();
    let mirror = mirror_enabled(&config);
    let key_path = config
        .house
        .as_ref()
        .and_then(|house| house.signing_key_path.as_deref());
    if let Err(code) = exchange_bots::guard::check(
        &config_text,
        &venue_id,
        None,
        mirror,
        key_path,
        env!("CARGO_MANIFEST_DIR"),
    ) {
        eprintln!("{code}");
        std::process::exit(1);
    }
    if venue_id != "internal" {
        let venue = match fetch_venue(&exchange_url).await {
            Ok(body) => body,
            Err(error) => {
                eprintln!("VENUE_MISMATCH");
                warn!("venue lookup failed: {error}");
                std::process::exit(1);
            }
        };
        let remote = venue
            .get("venue_id")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if let Err(code) = exchange_bots::guard::check(
            &config_text,
            &venue_id,
            Some(remote),
            mirror,
            key_path,
            env!("CARGO_MANIFEST_DIR"),
        ) {
            eprintln!("{code}");
            std::process::exit(1);
        }
        let mode = venue.get("liquidity_mode").and_then(|value| value.as_str());
        let regime = venue
            .get("regime")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if let Err(code) = exchange_bots::guard::book_check(
            &venue_id,
            regime,
            mirror,
            bot_enabled(&config, true),
            bot_enabled(&config, false),
            user_address_present(&config),
            mode,
        ) {
            eprintln!("{code}");
            std::process::exit(1);
        }
    }

    // Hyperliquid mirror, LMSR, and the synthetic trader are for the internal
    // USDC book. Venue vn lists VND markets, has no faucet, and refuses new
    // orders while markets stay `pending_notice`. Starting those bots here
    // used to 404 on `BTC/USDC` and exit 1, which made Docker restart forever.
    if venue_id == "vn" {
        warn!(
            "Venue vn: not starting BTC/USDC or BP/USDC bots. \
             House quoting is a later venue step; this process stays idle."
        );
        park_until_shutdown().await;
        return Ok(());
    }

    let listed_markets = list_markets(&exchange_url)
        .await
        .context("Failed to list markets from exchange")?;
    let available_markets: HashSet<String> = listed_markets
        .iter()
        .map(|market| market.id.clone())
        .collect();
    info!(
        "📈 Markets on exchange: {}",
        if available_markets.is_empty() {
            "(none)".to_string()
        } else {
            let mut ids: Vec<_> = available_markets.iter().cloned().collect();
            ids.sort();
            ids.join(", ")
        }
    );

    let mut handles = vec![];

    if let Some(btc_config) = &config.markets.btc_usdc {
        if btc_config.enabled {
            let spot_markets: Vec<_> = listed_markets
                .iter()
                .filter(|market| market.quote_ticker == "USDC" && market.base_ticker != "BP")
                .cloned()
                .collect();
            if spot_markets.is_empty() {
                warn!("Skipping Hyperliquid mirrors: no USDC spot market is listed");
            }
            for market in spot_markets {
                info!("🟡 {} market enabled", market.id);
                let maker = if market.base_ticker == "BTC" {
                    btc_config
                        .orderbook_mirror
                        .as_ref()
                        .map(|cfg| cfg.user_address.clone())
                        .unwrap_or_else(|| "maker_bot".to_string())
                } else {
                    format!("maker_{}", market.base_ticker.to_ascii_lowercase())
                };
                let taker = if market.base_ticker == "BTC" {
                    btc_config
                        .trade_mirror
                        .as_ref()
                        .map(|cfg| cfg.user_address.clone())
                        .unwrap_or_else(|| "taker_bot".to_string())
                } else {
                    format!("taker_{}", market.base_ticker.to_ascii_lowercase())
                };
                let depth = btc_config
                    .orderbook_mirror
                    .as_ref()
                    .map(|cfg| cfg.depth_levels)
                    .unwrap_or(4);
                let interval = btc_config
                    .orderbook_mirror
                    .as_ref()
                    .map(|cfg| cfg.update_interval_ms)
                    .unwrap_or(2500);

                if btc_config
                    .orderbook_mirror
                    .as_ref()
                    .map(|cfg| cfg.enabled)
                    .unwrap_or(true)
                {
                    let bot_config = OrderbookMirrorConfig {
                        market_id: market.id.clone(),
                        user_address: maker,
                        depth_levels: depth,
                        update_interval_ms: interval,
                    };

                    info!("📖 Initializing orderbook mirror bot for {}", market.id);
                    let client = ExchangeClient::new(&exchange_url);
                    match OrderbookMirrorBot::new(bot_config, client).await {
                        Ok(mut bot) => {
                            let handle = tokio::spawn(async move {
                                if let Err(e) = bot.start().await {
                                    tracing::error!("❌ Orderbook bot error: {}", e);
                                }
                            });
                            handles.push(handle);
                        }
                        Err(e) => warn!("Skipping orderbook mirror for {}: {e}", market.id),
                    }
                }

                if btc_config
                    .trade_mirror
                    .as_ref()
                    .map(|cfg| cfg.enabled)
                    .unwrap_or(true)
                {
                    let bot_config = TradeMirrorConfig {
                        market_id: market.id.clone(),
                        user_address: taker,
                    };

                    info!("💱 Initializing trade mirror bot for {}", market.id);
                    let client = ExchangeClient::new(&exchange_url);
                    match TradeMirrorBot::new(bot_config, client).await {
                        Ok(mut bot) => {
                            let handle = tokio::spawn(async move {
                                if let Err(e) = bot.start().await {
                                    tracing::error!("❌ Trade bot error: {}", e);
                                }
                            });
                            handles.push(handle);
                        }
                        Err(e) => warn!("Skipping trade mirror for {}: {e}", market.id),
                    }
                }
            }
        }
    }

    if let Some(bp_config) = &config.markets.bp_usdc {
        if bp_config.enabled {
            if !available_markets.contains("BP/USDC") {
                warn!("Skipping BP/USDC bots: market is not listed on this exchange");
            } else {
                info!("🔵 BP/USDC market enabled");

                if let Some(lmsr_config) = &bp_config.lmsr {
                    if lmsr_config.enabled {
                        let bot_config = LmsrConfig {
                            user_address: lmsr_config.user_address.clone(),
                            liquidity_param: lmsr_config.liquidity_param,
                            initial_probability: lmsr_config.initial_probability,
                            update_interval_ms: lmsr_config.update_interval_ms,
                            spread_bps: lmsr_config.spread_bps,
                        };

                        info!("📊 Initializing LMSR market maker for BP/USDC");
                        let client = ExchangeClient::new(&exchange_url);
                        let mut bot = LmsrMarketMakerBot::new(bot_config, client)
                            .await
                            .context("Failed to initialize LMSR market maker")?;

                        let handle = tokio::spawn(async move {
                            if let Err(e) = bot.start().await {
                                tracing::error!("❌ LMSR bot error: {}", e);
                            }
                        });
                        handles.push(handle);
                    }
                }

                if let Some(trader_config) = &bp_config.synthetic_trader {
                    if trader_config.enabled {
                        let bot_config = SyntheticTraderConfig {
                            user_address: trader_config.user_address.clone(),
                            min_interval_ms: trader_config.min_interval_ms,
                            max_interval_ms: trader_config.max_interval_ms,
                            min_size: trader_config.min_size,
                            max_size: trader_config.max_size,
                            buy_probability: trader_config.buy_probability,
                        };

                        info!("🎲 Initializing synthetic trader for BP/USDC");
                        let client = ExchangeClient::new(&exchange_url);
                        let mut bot = SyntheticTraderBot::new(bot_config, client)
                            .await
                            .context("Failed to initialize synthetic trader")?;

                        let handle = tokio::spawn(async move {
                            if let Err(e) = bot.start().await {
                                tracing::error!("❌ Synthetic trader error: {}", e);
                            }
                        });
                        handles.push(handle);
                    }
                }
            }
        }
    }

    if handles.is_empty() {
        warn!("No bots started for venue {venue_id}; process stays idle so the container does not restart-loop");
        park_until_shutdown().await;
        return Ok(());
    }

    info!("✅ All enabled bots are running ({} total)", handles.len());

    for handle in handles {
        let _ = handle.await;
    }

    Ok(())
}

fn user_address_present(config: &Config) -> bool {
    let btc = config.markets.btc_usdc.as_ref().is_some_and(|market| {
        market
            .orderbook_mirror
            .as_ref()
            .is_some_and(|bot| !bot.user_address.is_empty())
            || market
                .trade_mirror
                .as_ref()
                .is_some_and(|bot| !bot.user_address.is_empty())
    });
    btc
}

fn bot_enabled(config: &Config, lmsr: bool) -> bool {
    config.markets.bp_usdc.as_ref().is_some_and(|market| {
        if lmsr {
            market.lmsr.as_ref().is_some_and(|bot| bot.enabled)
        } else {
            market
                .synthetic_trader
                .as_ref()
                .is_some_and(|bot| bot.enabled)
        }
    })
}

async fn fetch_venue(exchange_url: &str) -> Result<serde_json::Value> {
    let response = reqwest::Client::new()
        .get(format!("{exchange_url}/api/venue"))
        .send()
        .await
        .context("GET /api/venue")?;
    response.json().await.context("venue json")
}

fn mirror_enabled(config: &Config) -> bool {
    let btc = config.markets.btc_usdc.as_ref().is_some_and(|market| {
        market.enabled
            && (market
                .orderbook_mirror
                .as_ref()
                .is_some_and(|bot| bot.enabled)
                || market.trade_mirror.as_ref().is_some_and(|bot| bot.enabled))
    });
    let bp = config.markets.bp_usdc.as_ref().is_some_and(|market| {
        market.enabled
            && (market.lmsr.as_ref().is_some_and(|bot| bot.enabled)
                || market
                    .synthetic_trader
                    .as_ref()
                    .is_some_and(|bot| bot.enabled))
    });
    btc || bp
}

async fn list_markets(exchange_url: &str) -> Result<Vec<backend::models::domain::Market>> {
    let client = ExchangeClient::new(exchange_url);
    client
        .get_markets()
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))
}

async fn park_until_shutdown() {
    info!("exchange-bots idle until shutdown");
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sigterm) => {
                tokio::select! {
                    _ = ctrl_c => {}
                    _ = sigterm.recv() => {}
                }
            }
            Err(e) => {
                warn!("Could not listen for SIGTERM ({e}); waiting for Ctrl-C");
                let _ = ctrl_c.await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = ctrl_c.await;
    }
}
