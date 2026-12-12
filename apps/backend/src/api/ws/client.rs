//! WebSocket client message handling - processes messages from clients

use axum::extract::ws::{Message, WebSocket};
use futures::StreamExt;
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::time::Instant;
use uuid::Uuid;

use crate::auth;
use crate::db::Db;
use crate::models::api::{ClientMessage, ServerMessage, SubscriptionChannel};
use crate::models::domain::Subscription;

use super::SocketState;

/// Handle incoming messages from the client
pub(super) async fn handle_client_messages(
    mut receiver: futures::stream::SplitStream<WebSocket>,
    socket_state: Arc<RwLock<SocketState>>,
    ack_tx: tokio::sync::mpsc::UnboundedSender<ServerMessage>,
    db: Db,
    client_ip: Option<String>,
) {
    while let Some(msg) = receiver.next().await {
        match msg {
            Ok(Message::Text(text)) => {
                if let Ok(client_msg) = serde_json::from_str::<ClientMessage>(&text) {
                    match client_msg {
                        ClientMessage::Auth { token } => {
                            match db
                                .account_for_session_token(&auth::token_hash(&token))
                                .await
                            {
                                Ok(Some(account)) => {
                                    let mut state = socket_state.write().await;
                                    state.account_id = Some(account.id);
                                    state.signing_address = Some(account.signing_address);
                                    drop(state);
                                    let _ = ack_tx.send(ServerMessage::Authed {
                                        account_id: account.id.to_string(),
                                    });
                                }
                                Err(error) => {
                                    let _ = ack_tx.send(ServerMessage::Error {
                                        message: error.to_string(),
                                        code: error.error_code(),
                                    });
                                }
                                Ok(None) => {
                                    let _ = ack_tx.send(ServerMessage::Error {
                                        message: "Authentication required".to_string(),
                                        code: "UNAUTHENTICATED".to_string(),
                                    });
                                }
                            }
                        }
                        ClientMessage::AuthApi {
                            key_id,
                            timestamp,
                            signature,
                        } => {
                            match auth::authenticate_ws_api_key(
                                &db,
                                &key_id,
                                timestamp,
                                &signature,
                                client_ip.as_deref(),
                            )
                            .await
                            {
                                Ok(account) => {
                                    let mut state = socket_state.write().await;
                                    state.account_id = Some(account.id);
                                    state.signing_address = Some(account.signing_address);
                                    drop(state);
                                    let _ = ack_tx.send(ServerMessage::Authed {
                                        account_id: account.id.to_string(),
                                    });
                                }
                                Err(error) => {
                                    let _ = ack_tx.send(ServerMessage::Error {
                                        message: error.to_string(),
                                        code: error.error_code(),
                                    });
                                }
                            }
                        }
                        ClientMessage::Subscribe {
                            channel,
                            market_id,
                            user_address,
                            account_id,
                        } => {
                            if let Some(error) = subscribe(
                                &socket_state,
                                &ack_tx,
                                channel,
                                market_id.as_deref(),
                                user_address.as_deref(),
                                account_id.as_deref(),
                                true,
                            )
                            .await
                            {
                                let _ = ack_tx.send(error);
                            }
                        }
                        ClientMessage::Unsubscribe {
                            channel,
                            market_id,
                            user_address,
                            account_id,
                        } => {
                            if let Some(error) = subscribe(
                                &socket_state,
                                &ack_tx,
                                channel,
                                market_id.as_deref(),
                                user_address.as_deref(),
                                account_id.as_deref(),
                                false,
                            )
                            .await
                            {
                                let _ = ack_tx.send(error);
                            }
                        }
                        ClientMessage::Ping => {
                            let _ = ack_tx.send(ServerMessage::Pong);
                        }
                    }
                }
            }
            Ok(Message::Pong(_)) => {
                socket_state.write().await.last_pong = Instant::now();
            }
            Ok(Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }
}

async fn subscribe(
    socket_state: &Arc<RwLock<SocketState>>,
    ack_tx: &tokio::sync::mpsc::UnboundedSender<ServerMessage>,
    channel: SubscriptionChannel,
    market_id: Option<&str>,
    user_address: Option<&str>,
    claimed_account: Option<&str>,
    add: bool,
) -> Option<ServerMessage> {
    let state = socket_state.read().await;
    let session_account = state.account_id;
    let signing_address = state.signing_address.clone();
    drop(state);

    let private = matches!(
        channel,
        SubscriptionChannel::UserFills
            | SubscriptionChannel::UserOrders
            | SubscriptionChannel::UserBalances
    );
    if private && session_account.is_none() {
        return Some(ServerMessage::Error {
            message: "Authentication required".to_string(),
            code: "UNAUTHENTICATED".to_string(),
        });
    }
    if let (Some(sent), Some(ours)) = (user_address, signing_address.as_deref()) {
        if !sent.eq_ignore_ascii_case(ours) {
            return Some(ServerMessage::Error {
                message: "Forbidden".to_string(),
                code: "FORBIDDEN".to_string(),
            });
        }
    }
    if let Some(claimed) = claimed_account {
        let Ok(claimed_id) = Uuid::parse_str(claimed) else {
            return Some(ServerMessage::Error {
                message: "Forbidden".to_string(),
                code: "FORBIDDEN".to_string(),
            });
        };
        if session_account != Some(claimed_id) {
            return Some(ServerMessage::Error {
                message: "Forbidden".to_string(),
                code: "FORBIDDEN".to_string(),
            });
        }
    }

    let Some(subscription) = Subscription::from_channel(channel, market_id, session_account) else {
        return Some(ServerMessage::Error {
            message: "Invalid subscription".to_string(),
            code: "INVALID_PARAMETER".to_string(),
        });
    };
    let mut state = socket_state.write().await;
    if add {
        state.subscriptions.subscribe(subscription);
    } else {
        state.subscriptions.unsubscribe(&subscription);
    }
    state.last_subscription_change = Instant::now();
    drop(state);
    let account_id = session_account.map(|id| id.to_string()).filter(|_| private);
    let ack = if add {
        ServerMessage::Subscribed {
            channel,
            market_id: market_id.map(str::to_string),
            account_id,
        }
    } else {
        ServerMessage::Unsubscribed {
            channel,
            market_id: market_id.map(str::to_string),
            account_id,
        }
    };
    let _ = ack_tx.send(ack);
    None
}
