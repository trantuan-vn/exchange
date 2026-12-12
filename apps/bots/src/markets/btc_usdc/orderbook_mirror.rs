use super::hyperliquid::{HlMessage, HyperliquidClient, Orderbook};
use crate::utils::bot_helpers::{self, PlaceBudget, VenueCaps};
use anyhow::Result;
use backend::models::domain::{Market, OrderType, Side};
use exchange_sdk::ExchangeClient;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use uuid::Uuid;

/// Configuration for the orderbook mirror bot
#[derive(Clone)]
pub struct OrderbookMirrorConfig {
    pub market_id: String,       // e.g., "BTC/USDC"
    pub user_address: String,    // Bot's wallet address
    pub depth_levels: usize,     // How many levels to mirror (e.g., 5)
    pub update_interval_ms: u64, // Min time between order updates
}

/// Orderbook mirror bot - maintains liquidity by copying Hyperliquid's orderbook
pub struct OrderbookMirrorBot {
    config: OrderbookMirrorConfig,
    exchange_client: ExchangeClient,
    orderbook: Orderbook,
    active_orders: HashMap<String, Uuid>, // price_side -> order_id
    budget: PlaceBudget,
    caps: VenueCaps,
    base_decimals: u8,
    quote_decimals: u8,

    // Market configuration fetched from backend
    market: Market,
}

impl OrderbookMirrorBot {
    pub async fn new(
        config: OrderbookMirrorConfig,
        exchange_client: ExchangeClient,
    ) -> Result<Self> {
        info!(
            "Orderbook mirror bot initialized for market {}",
            config.market_id
        );

        // Fetch market configuration and auto-faucet initial funds
        let market = bot_helpers::fetch_market_and_faucet(
            &exchange_client,
            &config.market_id,
            &config.user_address,
        )
        .await?;
        let caps = bot_helpers::load_caps(&exchange_client).await;
        let base_decimals = exchange_client
            .get_token(&market.base_ticker)
            .await?
            .decimals;
        let quote_decimals = exchange_client
            .get_token(&market.quote_ticker)
            .await?
            .decimals;
        info!(
            "House caps for {}: quote {}, {} places/min, {} open",
            config.market_id,
            caps.max_order_quote,
            caps.max_orders_per_minute,
            caps.max_open_orders
        );

        // Use base ticker as coin symbol for Hyperliquid (e.g., "BTC" from "BTC/USDC")
        let coin = market.base_ticker.clone();
        let orderbook = Orderbook::new(coin.clone());

        Ok(Self {
            config,
            exchange_client,
            orderbook,
            active_orders: HashMap::new(),
            budget: PlaceBudget::new(caps.max_orders_per_minute.saturating_sub(4).max(8)),
            caps,
            base_decimals,
            quote_decimals,
            market,
        })
    }

    /// Start the bot
    pub async fn start(&mut self) -> Result<()> {
        info!(
            "Starting orderbook mirror bot for {} PERP -> {} market",
            self.market.base_ticker, self.config.market_id
        );
        info!(
            "Update interval: {}ms (throttling to prevent spam)",
            self.config.update_interval_ms
        );

        // Cancel all existing orders on startup to ensure clean state
        info!("Cancelling any existing orders from previous runs...");
        self.cancel_all_orders().await?;

        // Connect to Hyperliquid (perps by default)
        let hl_client = HyperliquidClient::new(self.market.base_ticker.clone());

        let (mut rx, _handle) = hl_client.start().await?;

        // Throttling: track last update time
        let mut last_sync = Instant::now();
        let update_interval = Duration::from_millis(self.config.update_interval_ms);

        // Process messages
        while let Some(msg) = rx.recv().await {
            match msg {
                HlMessage::L2Book(book_data) => {
                    // Update local orderbook snapshot (fast, in-memory)
                    if book_data.levels.len() >= 2 {
                        let bids = book_data.levels[0].clone();
                        let asks = book_data.levels[1].clone();
                        self.orderbook.update_from_l2(bids, asks);

                        // Only sync with exchange if enough time has passed (throttling)
                        let now = Instant::now();
                        if now.duration_since(last_sync) >= update_interval {
                            if let Err(e) = self.sync_orderbook().await {
                                error!("Failed to sync orderbook: {}", e);
                            }
                            last_sync = now;
                        }
                    }
                }
                HlMessage::Trade(_) => {
                    // Orderbook bot doesn't care about trades
                }
            }
        }

        Ok(())
    }

    /// Sync our exchange's orderbook with Hyperliquid without blowing the venue caps.
    async fn sync_orderbook(&mut self) -> Result<()> {
        let depth = self
            .config
            .depth_levels
            .min(self.caps.max_open_orders.saturating_div(2).max(1));
        let (bids, asks) = self.orderbook.get_top_levels(depth);

        let mut desired: HashMap<String, (Side, String, String)> = HashMap::new();
        for (side, levels) in [(Side::Sell, asks), (Side::Buy, bids)] {
            for level in levels {
                let Some(price) = bot_helpers::snap_price_to_tick(
                    &level.price.to_string(),
                    self.market.tick_size,
                    self.quote_decimals,
                ) else {
                    continue;
                };
                let Some(size) = bot_helpers::clip_size(
                    &price,
                    &level.quantity.to_string(),
                    self.base_decimals,
                    self.quote_decimals,
                    self.market.lot_size,
                    self.market.min_size,
                    self.caps.max_order_quote,
                    0,
                ) else {
                    continue;
                };
                let key = format!(
                    "{}_{}",
                    price,
                    if side == Side::Buy { "buy" } else { "sell" }
                );
                desired.insert(key, (side, price, size));
            }
        }

        let stale: Vec<String> = self
            .active_orders
            .keys()
            .filter(|key| !desired.contains_key(*key))
            .cloned()
            .collect();
        let stale_ids: Vec<Uuid> = stale
            .iter()
            .filter_map(|key| self.active_orders.remove(key))
            .collect();
        self.cancel_orders_list(stale_ids).await;

        let mut placed = 0usize;
        for (key, (side, price, size)) in desired {
            if self.active_orders.contains_key(&key) {
                continue;
            }
            if self.budget.remaining() == 0 {
                break;
            }
            if self.active_orders.len() >= self.caps.max_open_orders {
                break;
            }
            self.budget.record();
            match self
                .exchange_client
                .place_order_decimal(
                    self.config.market_id.clone(),
                    side,
                    OrderType::Limit,
                    price.clone(),
                    size,
                )
                .await
            {
                Ok(result) => {
                    placed += 1;
                    self.active_orders.insert(key, result.order.id);
                }
                Err(e) => {
                    let err_msg = e.to_string();
                    warn!("Failed to place {:?} order at {}: {}", side, price, err_msg);
                    self.auto_faucet_on_error(&err_msg).await;
                    if err_msg.contains("risk limit") {
                        break;
                    }
                }
            }
        }

        if placed > 0 {
            info!(
                "Quoted {} new levels on {} ({} resting)",
                placed,
                self.config.market_id,
                self.active_orders.len()
            );
        }

        Ok(())
    }

    /// Cancel a list of orders by ID
    async fn cancel_orders_list(&self, order_ids: Vec<Uuid>) {
        if order_ids.is_empty() {
            return;
        }

        let mut cancelled_count = 0;
        for order_id in order_ids {
            match self
                .exchange_client
                .cancel_order(order_id.to_string())
                .await
            {
                Ok(_) => {
                    cancelled_count += 1;
                }
                Err(e) => {
                    // It's okay if order is already filled/cancelled
                    warn!("Failed to cancel order {}: {}", order_id, e);
                }
            }
        }

        if cancelled_count > 0 {
            info!("Cancelled {} orders", cancelled_count);
        }
    }

    /// Cancel all active orders
    async fn cancel_all_orders(&mut self) -> Result<()> {
        // Use the new cancel_all_orders endpoint for efficient bulk cancellation
        match self
            .exchange_client
            .cancel_all_orders(Some(self.config.market_id.clone()))
            .await
        {
            Ok(result) => {
                info!(
                    "Cancelled {} orders for market {}",
                    result.count, self.config.market_id
                );
            }
            Err(e) => {
                warn!("Failed to cancel all orders: {}", e);
            }
        }

        self.active_orders.clear();
        Ok(())
    }

    /// Auto-faucet funds if we detect insufficient balance error
    async fn auto_faucet_on_error(&self, error_msg: &str) -> bool {
        bot_helpers::auto_faucet_on_error(
            &self.exchange_client,
            &self.config.user_address,
            &self.market,
            error_msg,
        )
        .await
    }
}
