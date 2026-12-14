//! WebSocket server message handling - sends messages to clients

use axum::{
    body::Bytes,
    extract::ws::{Message, WebSocket},
};
use futures::SinkExt;
use std::sync::Arc;
use tokio::sync::{broadcast, RwLock};
use tokio::time::interval;

use crate::models::api::{OrderbookData, PriceLevel, ServerMessage};
use crate::models::domain::{EngineEvent, Subscription};

use super::{
    state::SubscriptionSet, SocketState, PING_INTERVAL, PONG_TIMEOUT, SLOW_BUFFER, SLOW_FULL,
    UNSUBSCRIBED_TIMEOUT,
};

/// Handle outgoing messages to the client and ping/pong management
pub(super) async fn handle_server_messages(
    mut sender: futures::stream::SplitSink<WebSocket, Message>,
    mut event_rx: broadcast::Receiver<EngineEvent>,
    socket_state: Arc<RwLock<SocketState>>,
    mut ack_rx: tokio::sync::mpsc::UnboundedReceiver<ServerMessage>,
) {
    let mut ping_interval = interval(PING_INTERVAL);
    let (out_tx, mut out_rx) = tokio::sync::mpsc::channel::<Message>(SLOW_BUFFER);
    let mut pending: std::collections::VecDeque<Message> = std::collections::VecDeque::new();
    let mut full_since: Option<tokio::time::Instant> = None;

    loop {
        while let Some(message) = pending.pop_front() {
            match out_tx.try_send(message) {
                Ok(()) => full_since = None,
                Err(tokio::sync::mpsc::error::TrySendError::Full(message)) => {
                    pending.push_front(message);
                    full_since.get_or_insert_with(tokio::time::Instant::now);
                    break;
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => return,
            }
        }
        if full_since.is_some_and(|since| since.elapsed() >= SLOW_FULL) {
            log::warn!("slow websocket closed");
            break;
        }
        let accept_in = pending.is_empty();

        tokio::select! {
            _ = ping_interval.tick() => {
                let state = socket_state.read().await;
                if state.last_pong.elapsed() > PONG_TIMEOUT {
                    log::warn!("No pong received for {:?}, disconnecting client", state.last_pong.elapsed());
                    break;
                }
                if state.subscriptions.is_empty() && state.last_subscription_change.elapsed() > UNSUBSCRIBED_TIMEOUT {
                    log::info!("Client has no subscriptions for {:?}, disconnecting", state.last_subscription_change.elapsed());
                    break;
                }
                drop(state);
                if sender.send(Message::Ping(Bytes::new())).await.is_err() {
                    log::error!("Failed to send ping, client disconnected");
                    break;
                }
            }
            Some(ack) = ack_rx.recv(), if accept_in => {
                if let Ok(json) = serde_json::to_string(&ack) {
                    pending.push_back(Message::Text(json.into()));
                }
            }
            Ok(event) = event_rx.recv(), if accept_in => {
                let state = socket_state.read().await;
                let mut messages = engine_event_to_messages(&event, &state.subscriptions);
                if let EngineEvent::TransferUpdated { account_id, transfer } = &event {
                    if state.account_id == Some(*account_id) {
                        messages.push(ServerMessage::Transfer { transfer: transfer.clone() });
                    }
                }
                drop(state);
                for server_msg in messages {
                    if let Ok(json) = serde_json::to_string(&server_msg) {
                        pending.push_back(Message::Text(json.into()));
                    }
                }
            }
            Some(message) = out_rx.recv() => {
                if sender.send(message).await.is_err() {
                    log::error!("Failed to send message to client");
                    break;
                }
                if out_tx.capacity() > 0 {
                    full_since = None;
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(200)), if full_since.is_some() => {}
        }
    }
}

/// Convert an EngineEvent to ServerMessage(s) for WebSocket transmission
/// Returns multiple messages if the event matches multiple subscription types
fn engine_event_to_messages(
    event: &EngineEvent,
    subscriptions: &SubscriptionSet,
) -> Vec<ServerMessage> {
    let mut messages = Vec::new();

    match event {
        EngineEvent::TradeExecuted { trade, market_seq } => {
            // Early return if no relevant subscriptions
            if !subscriptions.wants_event(event) {
                return messages;
            }

            let trade_data = crate::models::api::TradeData {
                id: trade.id.to_string(),
                market_id: trade.market_id.clone(),
                buyer_order_id: trade.buyer_order_id.to_string(),
                seller_order_id: trade.seller_order_id.to_string(),
                price: trade.price.to_string(),
                size: trade.size.to_string(),
                side: trade.side,
                timestamp: trade.timestamp.timestamp(),
            };
            let private_trade = crate::models::api::PrivateTradeData {
                id: trade.id.to_string(),
                market_id: trade.market_id.clone(),
                buyer_account_id: trade.buyer_account_id.to_string(),
                seller_account_id: trade.seller_account_id.to_string(),
                buyer_order_id: trade.buyer_order_id.to_string(),
                seller_order_id: trade.seller_order_id.to_string(),
                price: trade.price.to_string(),
                size: trade.size.to_string(),
                side: trade.side,
                timestamp: trade.timestamp.timestamp(),
            };

            // Send Trade message if subscribed to market-wide trades
            if subscriptions.has_subscription(&Subscription::Trades {
                market_id: trade.market_id.clone(),
            }) {
                messages.push(ServerMessage::Trade {
                    trade: trade_data.clone(),
                    market_seq: *market_seq,
                });
            }

            // Send UserFill message if subscribed to user fills (buyer or seller)
            if subscriptions.has_subscription(&Subscription::UserFills {
                account_id: trade.buyer_account_id,
            }) || subscriptions.has_subscription(&Subscription::UserFills {
                account_id: trade.seller_account_id,
            }) {
                messages.push(ServerMessage::UserFill {
                    trade: private_trade,
                    market_seq: *market_seq,
                });
            }
        }
        EngineEvent::OrderPlaced { order, market_seq } => {
            if subscriptions.wants_event(event) {
                messages.push(ServerMessage::UserOrder {
                    order_id: order.id.to_string(),
                    status: order.status.to_string(),
                    filled_size: order.filled_size.to_string(),
                    market_seq: *market_seq,
                });
            }
        }
        EngineEvent::OrderCancelled {
            order_id,
            market_seq,
            ..
        } => {
            if subscriptions.wants_event(event) {
                messages.push(ServerMessage::UserOrder {
                    order_id: order_id.to_string(),
                    status: "cancelled".to_string(),
                    filled_size: "0".to_string(),
                    market_seq: *market_seq,
                });
            }
        }
        EngineEvent::BalanceUpdated { balance } => {
            if subscriptions.wants_event(event) {
                messages.push(ServerMessage::UserBalance {
                    account_id: balance.account_id.to_string(),
                    token_ticker: balance.token_ticker.clone(),
                    available: balance.available.to_string(),
                    locked: balance.locked.to_string(),
                    withdrawing: balance.withdrawing.to_string(),
                    updated_at: balance.updated_at.timestamp(),
                });
            }
        }
        EngineEvent::TransferUpdated { .. } => {}
        EngineEvent::OrderbookSnapshot { orderbook } => {
            if subscriptions.wants_event(event) {
                messages.push(ServerMessage::Orderbook {
                    orderbook: OrderbookData {
                        market_id: orderbook.market_id.clone(),
                        bids: orderbook
                            .bids
                            .iter()
                            .map(|level| PriceLevel {
                                price: level.price.to_string(),
                                size: level.size.to_string(),
                            })
                            .collect(),
                        asks: orderbook
                            .asks
                            .iter()
                            .map(|level| PriceLevel {
                                price: level.price.to_string(),
                                size: level.size.to_string(),
                            })
                            .collect(),
                    },
                });
            }
        }
    }

    messages
}
