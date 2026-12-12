use super::types::{HlMessage, L2BookData, Subscription, SubscriptionRequest, TradeData};
use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{interval, Instant, MissedTickBehavior};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};

const HYPERLIQUID_WS: &str = "wss://api.hyperliquid.xyz/ws";

pub struct HyperliquidClient {
    coin: String,
}

impl HyperliquidClient {
    pub fn new(coin: String) -> Self {
        Self { coin }
    }

    /// Start streaming orderbook and trades
    pub async fn start(&self) -> Result<(mpsc::Receiver<HlMessage>, tokio::task::JoinHandle<()>)> {
        self.spawn(false).await
    }

    /// Trade feed only. Reconnect when Hyperliquid stops printing, even if pings still work.
    pub async fn start_trades(
        &self,
    ) -> Result<(mpsc::Receiver<HlMessage>, tokio::task::JoinHandle<()>)> {
        self.spawn(true).await
    }

    async fn spawn(
        &self,
        trades_only: bool,
    ) -> Result<(mpsc::Receiver<HlMessage>, tokio::task::JoinHandle<()>)> {
        let (tx, rx) = mpsc::channel(1000);
        let coin = self.coin.clone();
        let handle = tokio::spawn(async move {
            loop {
                if tx.is_closed() {
                    break;
                }
                if let Err(e) = Self::stream(coin.clone(), tx.clone(), trades_only).await {
                    error!("Hyperliquid stream error: {}", e);
                } else {
                    warn!("Hyperliquid stream ended for {coin}; reconnecting");
                }
                if tx.is_closed() {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
        Ok((rx, handle))
    }

    /// Stream orderbook and trades from Hyperliquid
    /// Note: Using just the coin symbol (e.g., "BTC") automatically connects to perpetual futures,
    /// which are much more active than spot markets
    async fn stream(coin: String, tx: mpsc::Sender<HlMessage>, trades_only: bool) -> Result<()> {
        info!("Connecting to Hyperliquid WebSocket for {} PERP", coin);

        let (ws_stream, _) = connect_async(HYPERLIQUID_WS).await?;
        let (mut write, mut read) = ws_stream.split();

        if !trades_only {
            // Subscribe to L2 orderbook (perps by default)
            let l2_sub = SubscriptionRequest {
                method: "subscribe".to_string(),
                subscription: Subscription {
                    sub_type: "l2Book".to_string(),
                    coin: coin.clone(),
                    n_sig_figs: Some(5), // Aggregate to 5 significant figures for finer granularity
                },
            };

            let l2_msg = serde_json::to_string(&l2_sub)?;
            write.send(Message::Text(l2_msg.into())).await?;
            info!("Subscribed to L2 book for {} PERP", coin);
        }

        // Subscribe to trades (perps by default)
        let trade_sub = SubscriptionRequest {
            method: "subscribe".to_string(),
            subscription: Subscription {
                sub_type: "trades".to_string(),
                coin: coin.clone(),
                n_sig_figs: None, // Not applicable for trades
            },
        };

        let trade_msg = serde_json::to_string(&trade_sub)?;
        write.send(Message::Text(trade_msg.into())).await?;
        info!("Subscribed to trades for {} PERP", coin);

        // Hyperliquid drops a quiet socket. Ping keeps the trade feed alive, and
        // an idle socket is closed so the outer loop reconnects.
        let mut ping = interval(Duration::from_secs(20));
        ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut last_msg = Instant::now();
        let mut last_trade = Instant::now();
        loop {
            tokio::select! {
                _ = ping.tick() => {
                    if last_msg.elapsed() > Duration::from_secs(50) {
                        anyhow::bail!("Hyperliquid stream idle for {coin}");
                    }
                    if trades_only && last_trade.elapsed() > Duration::from_secs(90) {
                        anyhow::bail!("Hyperliquid trades idle for {coin}");
                    }
                    write
                        .send(Message::Text("{\"method\":\"ping\"}".into()))
                        .await?;
                }
                msg = read.next() => {
                    let Some(msg) = msg else { break; };
                    last_msg = Instant::now();
                    match msg {
                        Ok(Message::Text(text)) => {
                            if let Ok(wrapper) = serde_json::from_str::<serde_json::Value>(&text) {
                                let channel = wrapper.get("channel").and_then(|v| v.as_str());
                                match channel {
                                    Some("l2Book") => {
                                        if let Ok(book) = serde_json::from_value::<L2BookData>(
                                            wrapper.get("data").cloned().unwrap_or_default(),
                                        ) {
                                            if tx.send(HlMessage::L2Book(book)).await.is_err() {
                                                warn!("Receiver dropped");
                                                break;
                                            }
                                        }
                                    }
                                    Some("trades") => {
                                        last_trade = Instant::now();
                                        if let Ok(trades) = serde_json::from_value::<Vec<TradeData>>(
                                            wrapper.get("data").cloned().unwrap_or_default(),
                                        ) {
                                            if tx.send(HlMessage::Trade(trades)).await.is_err() {
                                                warn!("Receiver dropped");
                                                break;
                                            }
                                        }
                                    }
                                    _ => {
                                        debug!("Unknown channel or message: {}", text);
                                    }
                                }
                            }
                        }
                        Ok(Message::Ping(data)) => {
                            let _ = write.send(Message::Pong(data)).await;
                        }
                        Ok(Message::Close(_)) => {
                            info!("WebSocket closed by server");
                            break;
                        }
                        Err(e) => {
                            error!("WebSocket error: {}", e);
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        Ok(())
    }
}
