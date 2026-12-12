use super::hyperliquid::{HlMessage, HyperliquidClient};
use crate::utils::bot_helpers::{self, PlaceBudget, VenueCaps};
use anyhow::Result;
use backend::models::domain::{Market, OrderType, Side};
use exchange_sdk::ExchangeClient;
use tracing::{error, info, warn};

/// Configuration for the trade mirror bot
#[derive(Clone)]
pub struct TradeMirrorConfig {
    pub market_id: String,    // e.g., "BTC/USDC"
    pub user_address: String, // Bot's wallet address
}

/// Trade mirror bot - creates realistic trading activity by copying Hyperliquid trades
pub struct TradeMirrorBot {
    config: TradeMirrorConfig,
    exchange_client: ExchangeClient,
    budget: PlaceBudget,
    caps: VenueCaps,
    base_decimals: u8,
    quote_decimals: u8,

    // Market configuration fetched from backend
    market: Market,
}

impl TradeMirrorBot {
    pub async fn new(config: TradeMirrorConfig, exchange_client: ExchangeClient) -> Result<Self> {
        info!(
            "Trade mirror bot initialized for market {}",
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

        Ok(Self {
            config,
            exchange_client,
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
            "Starting trade mirror bot for {} PERP -> {} market",
            self.market.base_ticker, self.config.market_id
        );

        // Connect to Hyperliquid (perps by default)
        let hl_client = HyperliquidClient::new(self.market.base_ticker.clone());

        let (mut rx, _handle) = hl_client.start_trades().await?;

        // Process messages
        while let Some(msg) = rx.recv().await {
            match msg {
                HlMessage::L2Book(_) => {
                    // Trade bot doesn't care about orderbook
                }
                HlMessage::Trade(trades) => {
                    // Mirror each trade
                    for trade in trades {
                        if let Err(e) = self.mirror_trade(&trade.px, &trade.sz, &trade.side).await {
                            error!("Failed to mirror trade: {}", e);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Mirror a Hyperliquid trade on our exchange
    async fn mirror_trade(
        &mut self,
        price_str: &str,
        size_str: &str,
        side_str: &str,
    ) -> Result<()> {
        // Determine side from Hyperliquid:
        // "A" = ask/sell (seller initiated), "B" = bid/buy (buyer initiated)
        let side = match side_str {
            "A" => Side::Sell,
            "B" => Side::Buy,
            _ => {
                warn!("Unknown trade side: {}", side_str);
                return Ok(());
            }
        };

        if self.budget.remaining() == 0 {
            return Ok(());
        }

        let buy = side == Side::Buy;
        let Some(price) = bot_helpers::market_protection_price(
            price_str,
            buy,
            self.market.tick_size,
            self.quote_decimals,
            self.market.max_slippage_bps,
        ) else {
            return Ok(());
        };
        let Some(size) = bot_helpers::clip_size(
            &price,
            size_str,
            self.base_decimals,
            self.quote_decimals,
            self.market.lot_size,
            self.market.min_size,
            self.caps.max_order_quote,
            0,
        ) else {
            return Ok(());
        };
        // Count the attempt before sending: rejected places still consume the venue minute cap.
        self.budget.record();

        info!(
            "Mirroring {} trade: {:?} {} @ {}",
            self.market.base_ticker, side, size, price
        );

        match self
            .exchange_client
            .place_order_decimal(
                self.config.market_id.clone(),
                side,
                OrderType::Market,
                price,
                size,
            )
            .await
        {
            Ok(result) => {
                info!(
                    "Trade mirrored successfully: {} trades executed",
                    result.trades.len()
                );
            }
            Err(e) => {
                let err_msg = e.to_string();
                warn!("Failed to place trade mirror order: {}", err_msg);
                self.auto_faucet_on_error(&err_msg).await;
            }
        }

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
