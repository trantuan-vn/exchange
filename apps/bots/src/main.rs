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

    let available_markets = list_market_ids(&exchange_url)
        .await
        .context("Failed to list markets from exchange")?;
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
            if !available_markets.contains("BTC/USDC") {
                warn!("Skipping BTC/USDC bots: market is not listed on this exchange");
            } else {
                info!("🟡 BTC/USDC market enabled");

                if let Some(ob_config) = &btc_config.orderbook_mirror {
                    if ob_config.enabled {
                        let bot_config = OrderbookMirrorConfig {
                            market_id: "BTC/USDC".to_string(),
                            user_address: ob_config.user_address.clone(),
                            depth_levels: ob_config.depth_levels,
                            update_interval_ms: ob_config.update_interval_ms,
                        };

                        info!("📖 Initializing orderbook mirror bot for BTC/USDC");
                        let client = ExchangeClient::new(&exchange_url);
                        let mut bot = OrderbookMirrorBot::new(bot_config, client)
                            .await
                            .context("Failed to initialize orderbook mirror bot")?;

                        let handle = tokio::spawn(async move {
                            if let Err(e) = bot.start().await {
                                tracing::error!("❌ Orderbook bot error: {}", e);
                            }
                        });
                        handles.push(handle);
                    }
                }

                if let Some(tm_config) = &btc_config.trade_mirror {
                    if tm_config.enabled {
                        let bot_config = TradeMirrorConfig {
                            market_id: "BTC/USDC".to_string(),
                            user_address: tm_config.user_address.clone(),
                        };

                        info!("💱 Initializing trade mirror bot for BTC/USDC");
                        let client = ExchangeClient::new(&exchange_url);
                        let mut bot = TradeMirrorBot::new(bot_config, client)
                            .await
                            .context("Failed to initialize trade mirror bot")?;

                        let handle = tokio::spawn(async move {
                            if let Err(e) = bot.start().await {
                                tracing::error!("❌ Trade bot error: {}", e);
                            }
                        });
                        handles.push(handle);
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

async fn list_market_ids(exchange_url: &str) -> Result<HashSet<String>> {
    let client = ExchangeClient::new(exchange_url);
    let markets = client
        .get_markets()
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(markets.into_iter().map(|market| market.id).collect())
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
