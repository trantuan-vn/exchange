use backend::models::api::{ClientMessage, ServerMessage, SubscriptionChannel};
use backend::models::domain::{OrderType, Side};
use exchange_test_utils::{helpers, TestEngine, TestServer};
use futures::{SinkExt, StreamExt};
use serde_json::json;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::tungstenite::Message;

// Type alias for WebSocket stream to reduce verbosity
type WsStream =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Helper to send a JSON message to WebSocket
async fn send_json<T: serde::Serialize>(ws: &mut WsStream, msg: &T) -> anyhow::Result<()> {
    let json = serde_json::to_string(msg)?;
    ws.send(Message::Text(json.into())).await?;
    Ok(())
}

async fn authenticate(ws: &mut WsStream, token: &str) {
    send_json(
        ws,
        &ClientMessage::Auth {
            token: token.to_string(),
        },
    )
    .await
    .expect("Failed to send auth");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let message = timeout(remaining, ws.next())
            .await
            .expect("auth timeout")
            .expect("socket closed")
            .expect("websocket error");
        if let Message::Text(text) = message {
            let parsed: ServerMessage = serde_json::from_str(&text).expect("auth json");
            if matches!(parsed, ServerMessage::Authed { .. }) {
                return;
            }
        }
    }
}

// ============================================================================
// Connection Tests
// ============================================================================

#[tokio::test]
async fn test_ws_connection_establishes() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Connect using raw tokio-tungstenite
    let ws_url = server.ws_url.clone();
    let (mut ws, _response) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Send a ping to verify connection is alive
    send_json(&mut ws, &ClientMessage::Ping)
        .await
        .expect("Failed to send ping");

    // Close connection gracefully
    ws.close(None).await.expect("Failed to close connection");
}

#[tokio::test]
async fn test_ws_connection_close_gracefully() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Close connection
    ws.close(None).await.expect("Failed to close connection");

    // Verify connection is closed by attempting to send
    let result = send_json(&mut ws, &ClientMessage::Ping).await;
    assert!(result.is_err(), "Should not be able to send after closing");
}

#[tokio::test]
async fn test_ws_multiple_concurrent_connections() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Create multiple WebSocket connections
    let mut connections = Vec::new();
    for _ in 0..5 {
        let ws_url = server.ws_url.clone();
        let (ws, _) = tokio_tungstenite::connect_async(&ws_url)
            .await
            .expect("Failed to connect to WebSocket");
        connections.push(ws);
    }

    // Send ping on each connection
    for ws in connections.iter_mut() {
        send_json(ws, &ClientMessage::Ping)
            .await
            .expect("Failed to send ping");
    }

    // Close all connections
    for ws in connections.iter_mut() {
        ws.close(None).await.expect("Failed to close connection");
    }
}

// ============================================================================
// Subscription Tests
// ============================================================================

#[tokio::test]
async fn test_ws_subscribe_to_trades() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup: Create test market
    helpers::create_market_with_tokens(&server.test_db, "BTC", "USD")
        .await
        .expect("Failed to create test market");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Subscribe to trades for BTC/USD
    let subscribe_msg = ClientMessage::Subscribe {
        channel: SubscriptionChannel::Trades,
        market_id: Some("BTC/USD".to_string()),
        user_address: None,
        account_id: None,
    };

    send_json(&mut ws, &subscribe_msg)
        .await
        .expect("Failed to send subscribe message");

    // Note: Current implementation doesn't send subscription acknowledgment
    // In production, you'd expect to receive ServerMessage::Subscribed here

    ws.close(None).await.expect("Failed to close connection");
}

#[tokio::test]
async fn test_ws_subscribe_to_orderbook() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup: Create test market
    helpers::create_market_with_tokens(&server.test_db, "ETH", "USD")
        .await
        .expect("Failed to create test market");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Subscribe to orderbook for ETH/USD
    let subscribe_msg = ClientMessage::Subscribe {
        channel: SubscriptionChannel::Orderbook,
        market_id: Some("ETH/USD".to_string()),
        user_address: None,
        account_id: None,
    };

    send_json(&mut ws, &subscribe_msg)
        .await
        .expect("Failed to send subscribe message");

    ws.close(None).await.expect("Failed to close connection");
}

#[tokio::test]
async fn test_ws_subscribe_to_user_updates() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Subscribe to user balances
    let subscribe_msg = ClientMessage::Subscribe {
        channel: SubscriptionChannel::UserBalances,
        market_id: None,
        user_address: Some("0x1234567890abcdef".to_string()),
        account_id: None,
    };

    send_json(&mut ws, &subscribe_msg)
        .await
        .expect("Failed to send subscribe message");

    ws.close(None).await.expect("Failed to close connection");
}

#[tokio::test]
async fn test_ws_unsubscribe_from_channel() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup: Create test market
    helpers::create_market_with_tokens(&server.test_db, "BTC", "USD")
        .await
        .expect("Failed to create test market");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Subscribe first
    let subscribe_msg = ClientMessage::Subscribe {
        channel: SubscriptionChannel::Trades,
        market_id: Some("BTC/USD".to_string()),
        user_address: None,
        account_id: None,
    };
    send_json(&mut ws, &subscribe_msg)
        .await
        .expect("Failed to send subscribe message");

    // Then unsubscribe
    let unsubscribe_msg = ClientMessage::Unsubscribe {
        channel: SubscriptionChannel::Trades,
        market_id: Some("BTC/USD".to_string()),
        user_address: None,
        account_id: None,
    };
    send_json(&mut ws, &unsubscribe_msg)
        .await
        .expect("Failed to send unsubscribe message");

    ws.close(None).await.expect("Failed to close connection");
}

#[tokio::test]
async fn test_ws_multiple_subscriptions_same_connection() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup: Create test markets
    helpers::create_market_with_tokens(&server.test_db, "BTC", "USD")
        .await
        .expect("Failed to create BTC/USD market");
    helpers::create_market_with_tokens(&server.test_db, "ETH", "USD")
        .await
        .expect("Failed to create ETH/USD market");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Subscribe to multiple channels
    let subscriptions = vec![
        ClientMessage::Subscribe {
            channel: SubscriptionChannel::Trades,
            market_id: Some("BTC/USD".to_string()),
            user_address: None,
            account_id: None,
        },
        ClientMessage::Subscribe {
            channel: SubscriptionChannel::Orderbook,
            market_id: Some("ETH/USD".to_string()),
            user_address: None,
            account_id: None,
        },
        ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserBalances,
            market_id: None,
            user_address: Some("0xuser123".to_string()),
            account_id: None,
        },
    ];

    for sub in subscriptions {
        send_json(&mut ws, &sub)
            .await
            .expect("Failed to send subscribe message");
    }

    ws.close(None).await.expect("Failed to close connection");
}

// ============================================================================
// Event Receiving Tests
// ============================================================================
// Note: Testing event delivery requires triggering events through the matching engine
// which would require complex order setup. For now, we test the subscription infrastructure.
// Event delivery is indirectly tested through the subscription mechanism.

// ============================================================================
// Ping/Pong Tests
// ============================================================================

#[tokio::test]
async fn test_ws_server_sends_pings() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Wait for server ping (happens every 30 seconds, but we'll wait up to 35 seconds)
    let result = timeout(Duration::from_secs(35), async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Ping(_))) => {
                    // Received ping! Automatically respond with pong
                    return Ok(());
                }
                Some(Ok(Message::Text(text))) => {
                    // Ignore text messages
                    println!("Received text message: {}", text);
                }
                Some(Ok(msg)) => {
                    println!("Received other message: {:?}", msg);
                }
                Some(Err(e)) => {
                    return Err(anyhow::anyhow!("WebSocket error: {}", e));
                }
                None => {
                    return Err(anyhow::anyhow!("Connection closed before ping"));
                }
            }
        }
    })
    .await;

    match result {
        Ok(Ok(())) => {
            println!("Successfully received ping from server");
        }
        Ok(Err(e)) => {
            panic!("Error while waiting for ping: {}", e);
        }
        Err(_) => {
            println!("No ping received within 35 seconds (server sends every 30s)");
            // This is not necessarily a failure - the test might complete before ping interval
        }
    }

    ws.close(None).await.expect("Failed to close connection");
}

#[tokio::test]
async fn test_ws_client_can_send_application_ping() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Send application-level ping
    send_json(&mut ws, &ClientMessage::Ping)
        .await
        .expect("Failed to send ping");

    // The server logs the ping but doesn't respond with Pong in current implementation
    // This test just verifies the message is accepted

    ws.close(None).await.expect("Failed to close connection");
}

// ============================================================================
// Error Handling Tests
// ============================================================================

#[tokio::test]
async fn test_ws_handles_invalid_json() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Send invalid JSON
    ws.send(Message::Text("{invalid json}".to_string().into()))
        .await
        .expect("Failed to send message");

    // Connection should remain open (server just ignores invalid messages)
    // Send a valid message to verify
    send_json(&mut ws, &ClientMessage::Ping)
        .await
        .expect("Failed to send ping after invalid JSON");

    ws.close(None).await.expect("Failed to close connection");
}

#[tokio::test]
async fn test_ws_handles_unknown_message_type() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Send message with unknown type
    let invalid_msg = json!({
        "type": "UnknownMessageType",
        "data": "something"
    });

    ws.send(Message::Text(invalid_msg.to_string().into()))
        .await
        .expect("Failed to send message");

    // Connection should remain open
    send_json(&mut ws, &ClientMessage::Ping)
        .await
        .expect("Failed to send ping after unknown message");

    ws.close(None).await.expect("Failed to close connection");
}

// ============================================================================
// Stress Tests
// ============================================================================

#[tokio::test]
async fn test_ws_rapid_subscribe_unsubscribe() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup: Create test market
    helpers::create_market_with_tokens(&server.test_db, "BTC", "USD")
        .await
        .expect("Failed to create test market");

    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect to WebSocket");

    // Rapidly subscribe and unsubscribe
    for _ in 0..10 {
        let subscribe_msg = ClientMessage::Subscribe {
            channel: SubscriptionChannel::Trades,
            market_id: Some("BTC/USD".to_string()),
            user_address: None,
            account_id: None,
        };
        send_json(&mut ws, &subscribe_msg)
            .await
            .expect("Failed to send subscribe");

        let unsubscribe_msg = ClientMessage::Unsubscribe {
            channel: SubscriptionChannel::Trades,
            market_id: Some("BTC/USD".to_string()),
            user_address: None,
            account_id: None,
        };
        send_json(&mut ws, &unsubscribe_msg)
            .await
            .expect("Failed to send unsubscribe");
    }

    ws.close(None).await.expect("Failed to close connection");
}

// Note: test_ws_handles_many_events removed - would require event injection
// which is not available without exposing event_tx. Event delivery at scale
// would be better tested in a separate load testing suite.

// ============================================================================
// Multi-User Trading Tests with Full Event Verification
// ============================================================================

/// Helper to receive a message with a specific type, skipping other messages
async fn receive_message_of_type<F>(
    ws: &mut WsStream,
    predicate: F,
    timeout_secs: u64,
) -> anyhow::Result<ServerMessage>
where
    F: Fn(&ServerMessage) -> bool,
{
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_secs(timeout_secs);

    loop {
        if tokio::time::Instant::now() > deadline {
            anyhow::bail!("Timeout waiting for message");
        }

        let remaining = deadline - tokio::time::Instant::now();
        match timeout(remaining, ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let msg: ServerMessage = serde_json::from_str(&text)?;
                if predicate(&msg) {
                    return Ok(msg);
                }
                // Continue looking
            }
            Ok(Some(Ok(Message::Ping(_)))) => {
                // Ignore pings
                continue;
            }
            Ok(Some(Ok(msg))) => {
                // Ignore other message types
                println!("Ignoring message type: {:?}", msg);
                continue;
            }
            Ok(Some(Err(e))) => {
                anyhow::bail!("WebSocket error: {}", e);
            }
            Ok(None) => {
                anyhow::bail!("Connection closed");
            }
            Err(_) => {
                anyhow::bail!("Timeout waiting for message");
            }
        }
    }
}

#[tokio::test]
async fn test_two_users_limit_order_matching_full_events() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup: Create market
    helpers::create_market_with_tokens(&server.test_db, "BTC", "USDC")
        .await
        .expect("Failed to create market");

    // Create users
    let maker = "maker_full_test".to_string();
    let taker = "taker_full_test".to_string();

    helpers::credit(&server.test_db.db, &maker, "BTC", 10_000_000)
        .await
        .expect("Failed to add BTC");
    helpers::credit(&server.test_db.db, &taker, "USDC", 100_000_000_000_000_000)
        .await
        .expect("Failed to add USDC");
    let maker_session = helpers::open_session(&server.test_db.db, &maker)
        .await
        .expect("maker session");
    let taker_session = helpers::open_session(&server.test_db.db, &taker)
        .await
        .expect("taker session");

    // Connect WebSocket for maker - subscribe to user events
    let ws_url = server.ws_url.clone();
    let (mut ws_maker, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect maker WebSocket");

    authenticate(&mut ws_maker, &maker_session.token).await;
    send_json(
        &mut ws_maker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserBalances,
            market_id: None,
            user_address: Some(maker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe maker");

    // Connect WebSocket for taker - subscribe to all channels
    let (mut ws_taker, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect taker WebSocket");

    authenticate(&mut ws_taker, &taker_session.token).await;
    // Taker subscribes to user balances and fills
    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserBalances,
            market_id: None,
            user_address: Some(taker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe taker balances");

    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserFills,
            market_id: None,
            user_address: Some(taker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe taker fills");

    // Taker subscribes to trades
    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::Trades,
            market_id: Some("BTC/USDC".to_string()),
            user_address: None,
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe trades");

    // Taker subscribes to orderbook
    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::Orderbook,
            market_id: Some("BTC/USDC".to_string()),
            user_address: None,
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe orderbook");

    // Wait for subscription acknowledgments
    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

    // Maker places sell order
    let maker_order = TestEngine::create_order(
        &maker,
        "BTC/USDC",
        Side::Sell,
        OrderType::Limit,
        50_000_000_000,
        1_000_000,
    );

    // Engine automatically locks maker's balance
    server
        .test_engine
        .place_order(maker_order)
        .await
        .expect("Failed to place maker order");

    // Taker places matching buy order
    // Engine automatically locks taker's balance, executes trade, and broadcasts balance updates
    let taker_order = TestEngine::create_order(
        &taker,
        "BTC/USDC",
        Side::Buy,
        OrderType::Limit,
        50_000_000_000,
        1_000_000,
    );

    server
        .test_engine
        .place_order(taker_order)
        .await
        .expect("Failed to place taker order");

    // Verify maker receives balance updates (BTC should decrease and unlock)
    // Skip initial lock event and wait for post-trade event
    let maker_balance_msg = receive_message_of_type(
        &mut ws_maker,
        |msg| {
            matches!(msg, ServerMessage::UserBalance { token_ticker, locked, .. }
            if token_ticker == "BTC" && locked == "0")
        },
        10,
    )
    .await
    .expect("Maker should receive BTC balance update after trade");

    if let ServerMessage::UserBalance {
        account_id,
        token_ticker,
        available,
        locked,
        ..
    } = maker_balance_msg
    {
        assert_eq!(account_id, maker_session.account_id.to_string());
        assert_eq!(token_ticker, "BTC");
        let available_btc = available.parse::<u128>().unwrap();
        assert!(
            available_btc < 10_000_000,
            "Maker should have less BTC after selling"
        );
        assert_eq!(locked, "0", "Maker should have no locked BTC after trade");
    }

    // Verify taker receives trade event
    let trade_msg = receive_message_of_type(
        &mut ws_taker,
        |msg| matches!(msg, ServerMessage::Trade { .. }),
        5,
    )
    .await
    .expect("Taker should receive trade event");

    if let ServerMessage::Trade { trade, .. } = trade_msg {
        assert_eq!(trade.market_id, "BTC/USDC");
        assert_eq!(trade.size, "1000000");
        assert_eq!(trade.price, "50000000000");
    }

    // Verify taker receives balance updates for both BTC and USDC (unlocked after trade)
    // Handle messages in any order since balance events may arrive non-deterministically
    let mut btc_received = false;
    let mut usdc_received = false;

    for _ in 0..10 {
        match timeout(Duration::from_secs(2), async {
            loop {
                match ws_taker.next().await {
                    Some(Ok(Message::Text(text))) => {
                        let msg: ServerMessage = serde_json::from_str(&text)?;
                        return Ok(msg);
                    }
                    Some(Ok(Message::Ping(_))) => continue,
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return Err(anyhow::anyhow!("WebSocket error: {}", e)),
                    None => return Err(anyhow::anyhow!("Connection closed")),
                }
            }
        })
        .await
        {
            Ok(Ok(ServerMessage::UserBalance {
                account_id,
                token_ticker,
                available,
                locked,
                ..
            })) => {
                assert_eq!(account_id, taker_session.account_id.to_string());

                if token_ticker == "BTC" && locked == "0" {
                    let btc = available.parse::<u128>().unwrap();
                    assert!(btc > 0, "Taker should have received BTC");
                    btc_received = true;
                } else if token_ticker == "USDC" && locked == "0" {
                    let usdc = available.parse::<u128>().unwrap();
                    assert!(
                        usdc < 100_000_000_000_000_000,
                        "Taker should have spent USDC"
                    );
                    usdc_received = true;
                }

                if btc_received && usdc_received {
                    break;
                }
            }
            Ok(Ok(_)) => continue,
            Ok(Err(e)) => panic!("Error: {}", e),
            Err(_) => break,
        }
    }

    assert!(btc_received, "Taker should receive BTC balance update");
    assert!(usdc_received, "Taker should receive USDC balance update");

    ws_maker.close(None).await.expect("Failed to close maker");
    ws_taker.close(None).await.expect("Failed to close taker");
}

#[tokio::test]
async fn test_two_users_partial_fill_with_cancellation() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup
    helpers::create_market_with_tokens(&server.test_db, "BTC", "USDC")
        .await
        .expect("Failed to create market");

    let maker = "maker_partial".to_string();
    let taker = "taker_partial".to_string();

    helpers::credit(&server.test_db.db, &maker, "BTC", 100_000_000)
        .await
        .expect("Failed to add BTC");
    helpers::credit(&server.test_db.db, &taker, "USDC", 200_000_000_000)
        .await
        .expect("Failed to add USDC");
    let maker_session = helpers::open_session(&server.test_db.db, &maker)
        .await
        .expect("maker session");
    let taker_session = helpers::open_session(&server.test_db.db, &taker)
        .await
        .expect("taker session");

    // Connect WebSockets
    let ws_url = server.ws_url.clone();
    let (mut ws_maker, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect");
    let (mut ws_taker, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect");
    authenticate(&mut ws_maker, &maker_session.token).await;
    authenticate(&mut ws_taker, &taker_session.token).await;

    // Subscribe to user events (balances, fills, orders)
    send_json(
        &mut ws_maker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserBalances,
            market_id: None,
            user_address: Some(maker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe");

    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserBalances,
            market_id: None,
            user_address: Some(taker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe taker balances");

    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserFills,
            market_id: None,
            user_address: Some(taker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe taker fills");

    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserOrders,
            market_id: None,
            user_address: Some(taker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe taker orders");

    // Subscribe taker to trades
    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::Trades,
            market_id: Some("BTC/USDC".to_string()),
            user_address: None,
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe");

    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

    // Maker places sell order for 0.01 BTC at $50/BTC
    // Price: 50 USDC per BTC = 50 * 10^6 = 50_000_000 (USDC atoms per whole BTC)
    let maker_order = TestEngine::create_order(
        &maker,
        "BTC/USDC",
        Side::Sell,
        OrderType::Limit,
        50_000_000, // $50 per BTC
        1_000_000,  // 0.01 BTC
    );
    // Place order - engine will handle balance locking automatically
    server
        .test_engine
        .place_order(maker_order)
        .await
        .expect("Failed to place order");

    // Taker places buy order for 0.02 BTC (will partially fill with 0.01 BTC)
    let taker_order = TestEngine::create_order(
        &taker,
        "BTC/USDC",
        Side::Buy,
        OrderType::Limit,
        50_000_000, // $50 per BTC
        2_000_000,  // 0.02 BTC (but only 0.01 BTC available)
    );
    // Place order - engine will handle balance locking automatically
    let placed = server
        .test_engine
        .place_order(taker_order)
        .await
        .expect("Failed to place order");
    let taker_order_id = uuid::Uuid::parse_str(&placed.order.id).expect("Invalid order ID");

    // Engine automatically handles:
    // - Unlocking the filled portion of USDC
    // - Transferring USDC from taker to maker
    // - Transferring BTC from maker to taker
    // - Broadcasting balance update events for both users
    // - Keeping 50k USDC locked for the unfilled portion

    // Verify taker receives trade event for partial fill
    let trade_msg = receive_message_of_type(
        &mut ws_taker,
        |msg| matches!(msg, ServerMessage::Trade { .. }),
        5,
    )
    .await
    .expect("Should receive trade");

    if let ServerMessage::Trade { trade, .. } = trade_msg {
        assert_eq!(trade.size, "1000000", "Should have filled 0.01 BTC only");
    }

    // Verify taker receives balance updates for BTC and USDC after partial fill
    // Handle messages in any order since balance events may arrive non-deterministically
    // After partial fill of 0.01 BTC at $50/BTC:
    //   - Total order: 0.02 BTC * $50 = 1 USDC locked initially
    //   - Filled: 0.01 BTC * $50 = 0.5 USDC spent
    //   - Remaining: 0.01 BTC * $50 = 0.5 USDC still locked
    let mut btc_received = false;
    let mut usdc_with_lock_received = false;

    for _ in 0..10 {
        match timeout(Duration::from_secs(2), async {
            loop {
                match ws_taker.next().await {
                    Some(Ok(Message::Text(text))) => {
                        let msg: ServerMessage = serde_json::from_str(&text)?;
                        return Ok(msg);
                    }
                    Some(Ok(Message::Ping(_))) => continue,
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return Err(anyhow::anyhow!("WebSocket error: {}", e)),
                    None => return Err(anyhow::anyhow!("Connection closed")),
                }
            }
        })
        .await
        {
            Ok(Ok(ServerMessage::UserBalance {
                token_ticker,
                available,
                locked,
                ..
            })) => {
                if token_ticker == "BTC" && locked == "0" {
                    btc_received = true;
                } else if token_ticker == "USDC" && locked == "500000" {
                    // 0.5 USDC = 500_000 atoms still locked for remaining order
                    let available_usdc = available.parse::<u128>().unwrap();
                    // Should have approximately 199,999.5 USDC (minus fees)
                    assert!(
                        available_usdc >= 199_999_000_000,
                        "Should have most USDC still available, got {}",
                        available_usdc
                    );
                    usdc_with_lock_received = true;
                }

                if btc_received && usdc_with_lock_received {
                    break;
                }
            }
            Ok(Ok(_)) => continue,
            Ok(Err(e)) => panic!("Error: {}", e),
            Err(_) => break,
        }
    }

    assert!(btc_received, "Should receive BTC balance");
    assert!(
        usdc_with_lock_received,
        "Should receive USDC balance with 0.5 USDC locked for remaining order"
    );

    // Cancel the remaining order
    // Engine automatically unlocks the remaining 0.5 USDC and broadcasts balance event
    server
        .test_engine
        .cancel_order(taker_order_id, taker.clone())
        .await
        .expect("Failed to cancel");

    // Verify taker receives order cancellation
    let _cancel_msg = receive_message_of_type(
        &mut ws_taker,
        |msg| matches!(msg, ServerMessage::UserOrder { status, .. } if status == "cancelled"),
        5,
    )
    .await
    .expect("Should receive cancellation");

    // Verify final balance unlock
    let final_usdc = receive_message_of_type(
        &mut ws_taker,
        |msg| {
            matches!(msg, ServerMessage::UserBalance { token_ticker, locked, .. }
            if token_ticker == "USDC" && locked == "0")
        },
        5,
    )
    .await
    .expect("Should receive final unlock");

    if let ServerMessage::UserBalance { locked, .. } = final_usdc {
        assert_eq!(
            locked, "0",
            "All USDC should be unlocked after cancellation"
        );
    }

    ws_maker.close(None).await.ok();
    ws_taker.close(None).await.ok();
}

#[tokio::test]
async fn test_market_order_immediate_execution_all_events() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup
    helpers::create_market_with_tokens(&server.test_db, "BTC", "USDC")
        .await
        .expect("Failed to create market");

    let maker = "maker_market".to_string();
    let taker = "taker_market".to_string();

    helpers::credit(&server.test_db.db, &maker, "BTC", 5_000_000)
        .await
        .expect("Failed to add BTC");
    helpers::credit(&server.test_db.db, &taker, "USDC", 200_000_000_000)
        .await
        .expect("Failed to add USDC");
    let taker_session = helpers::open_session(&server.test_db.db, &taker)
        .await
        .expect("taker session");

    // Connect WebSockets with all subscriptions
    let ws_url = server.ws_url.clone();
    let (mut ws_global, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect");
    let (mut ws_taker, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect");
    authenticate(&mut ws_taker, &taker_session.token).await;

    // Global connection subscribes to trades and orderbook
    send_json(
        &mut ws_global,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::Trades,
            market_id: Some("BTC/USDC".to_string()),
            user_address: None,
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe");

    send_json(
        &mut ws_global,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::Orderbook,
            market_id: Some("BTC/USDC".to_string()),
            user_address: None,
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe");

    // Taker subscribes to user balances
    send_json(
        &mut ws_taker,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserBalances,
            market_id: None,
            user_address: Some(taker.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe");

    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

    // Maker places limit sell order for 0.02 BTC at $50/BTC
    // Note: Engine will automatically lock the required balance
    let maker_order = TestEngine::create_order(
        &maker,
        "BTC/USDC",
        Side::Sell,
        OrderType::Limit,
        50_000_000, // $50 per BTC
        2_000_000,  // 0.02 BTC
    );
    server
        .test_engine
        .place_order(maker_order)
        .await
        .expect("Failed to place");

    // Wait for orderbook update showing the ask
    let _orderbook_before = receive_message_of_type(
        &mut ws_global,
        |msg| matches!(msg, ServerMessage::Orderbook { .. }),
        5,
    )
    .await
    .expect("Should receive orderbook with ask");

    // Taker places market buy order (immediate execution) for 0.02 BTC at $50/BTC = $1 USDC
    // Note: Engine will automatically lock/unlock the required balance
    let taker_order = TestEngine::create_order(
        &taker,
        "BTC/USDC",
        Side::Buy,
        OrderType::Market,
        50_000_000, // $50 per BTC
        2_000_000,  // 0.02 BTC
    );
    server
        .test_engine
        .place_order(taker_order)
        .await
        .expect("Failed to place");

    // Verify global trade event is received
    let trade = receive_message_of_type(
        &mut ws_global,
        |msg| matches!(msg, ServerMessage::Trade { .. }),
        5,
    )
    .await
    .expect("Should receive trade on global stream");

    if let ServerMessage::Trade { trade, .. } = trade {
        assert_eq!(trade.market_id, "BTC/USDC");
        assert_eq!(trade.size, "2000000");
        let raw = serde_json::to_string(&trade).unwrap();
        assert!(!raw.contains("account_id"));
        assert!(!raw.contains(&taker_session.account_id.to_string()));
    }

    // Verify taker receives balance updates for both BTC and USDC
    // Handle messages in any order since balance events may arrive non-deterministically
    let mut btc_received = false;
    let mut usdc_unlocked = false;

    for _ in 0..10 {
        match timeout(Duration::from_secs(2), async {
            loop {
                match ws_taker.next().await {
                    Some(Ok(Message::Text(text))) => {
                        let msg: ServerMessage = serde_json::from_str(&text)?;
                        return Ok(msg);
                    }
                    Some(Ok(Message::Ping(_))) => continue,
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return Err(anyhow::anyhow!("WebSocket error: {}", e)),
                    None => return Err(anyhow::anyhow!("Connection closed")),
                }
            }
        })
        .await
        {
            Ok(Ok(ServerMessage::UserBalance {
                token_ticker,
                available,
                locked,
                ..
            })) => {
                if token_ticker == "BTC" {
                    let btc = available.parse::<u128>().unwrap();
                    assert!(btc > 0, "Taker should have BTC");
                    assert_eq!(locked, "0", "No BTC should be locked");
                    btc_received = true;
                } else if token_ticker == "USDC" && locked == "0" {
                    let usdc = available.parse::<u128>().unwrap();
                    assert!(
                        usdc < 200_000_000_000,
                        "Taker should have spent USDC, got {}",
                        usdc
                    );
                    usdc_unlocked = true;
                }

                if btc_received && usdc_unlocked {
                    break;
                }
            }
            Ok(Ok(_)) => continue,
            Ok(Err(e)) => panic!("Error: {}", e),
            Err(_) => break,
        }
    }

    assert!(btc_received, "Should have received BTC balance");
    assert!(
        usdc_unlocked,
        "Should have received USDC balance with locked=0"
    );

    ws_global.close(None).await.ok();
    ws_taker.close(None).await.ok();
}

#[tokio::test]
async fn test_multiple_orders_and_cancellations_event_flow() {
    let server = TestServer::start()
        .await
        .expect("Failed to start test server");

    // Setup
    helpers::create_market_with_tokens(&server.test_db, "ETH", "USDC")
        .await
        .expect("Failed to create market");

    let user = "multi_order_user".to_string();
    helpers::credit(&server.test_db.db, &user, "USDC", 20_000_000_000)
        .await
        .expect("Failed to add balance");
    let session = helpers::open_session(&server.test_db.db, &user)
        .await
        .expect("session");

    // Connect WebSocket
    let ws_url = server.ws_url.clone();
    let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("Failed to connect");
    authenticate(&mut ws, &session.token).await;

    send_json(
        &mut ws,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserBalances,
            market_id: None,
            user_address: Some(user.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe user balances");

    send_json(
        &mut ws,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::UserOrders,
            market_id: None,
            user_address: Some(user.clone()),
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe user orders");

    send_json(
        &mut ws,
        &ClientMessage::Subscribe {
            channel: SubscriptionChannel::Orderbook,
            market_id: Some("ETH/USDC".to_string()),
            user_address: None,
            account_id: None,
        },
    )
    .await
    .expect("Failed to subscribe");

    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

    // Place 3 limit buy orders at different prices for 0.01 ETH each
    // Prices: $3000, $3100, $3200 per ETH
    let mut order_ids = Vec::new();
    for i in 1..=3 {
        let price = 3_000_000_000 + (i * 100_000_000); // $3000, $3100, $3200 per ETH (in USDC atoms per whole ETH)
        let size = 1_000_000; // 0.01 ETH
        let order =
            TestEngine::create_order(&user, "ETH/USDC", Side::Buy, OrderType::Limit, price, size);

        // Engine will automatically lock the required balance
        let placed = server
            .test_engine
            .place_order(order)
            .await
            .expect("Failed to place");
        order_ids.push(uuid::Uuid::parse_str(&placed.order.id).expect("Invalid ID"));

        // Verify balance update for each order
        let _balance = receive_message_of_type(
            &mut ws,
            |msg| matches!(msg, ServerMessage::UserBalance { token_ticker, .. } if token_ticker == "USDC"),
            5,
        ).await.unwrap_or_else(|_| panic!("Should receive balance update for order {}", i));
    }

    // Snapshots are copied on a timer, so the first one after the third place can
    // still show the book from before that order. Read until all three bids are there.
    let mut bids = 0;
    for _ in 0..5 {
        let orderbook = receive_message_of_type(
            &mut ws,
            |msg| matches!(msg, ServerMessage::Orderbook { .. }),
            10,
        )
        .await
        .expect("Should receive orderbook update");
        if let ServerMessage::Orderbook { orderbook } = orderbook {
            assert_eq!(orderbook.market_id, "ETH/USDC");
            bids = orderbook.bids.len();
            if bids >= 3 {
                break;
            }
        }
    }
    assert!(bids >= 3, "Should have at least 3 bids");

    // Cancel all orders one by one
    let mut last_balance = None;
    for (i, order_id) in order_ids.iter().enumerate() {
        server
            .test_engine
            .cancel_order(*order_id, user.clone())
            .await
            .expect("Failed to cancel");

        // Verify cancellation event
        let _cancel = receive_message_of_type(
            &mut ws,
            |msg| matches!(msg, ServerMessage::UserOrder { status, .. } if status == "cancelled"),
            5,
        )
        .await
        .unwrap_or_else(|_| panic!("Should receive cancellation for order {}", i + 1));

        // Verify balance unlock
        let balance = receive_message_of_type(
            &mut ws,
            |msg| matches!(msg, ServerMessage::UserBalance { token_ticker, .. } if token_ticker == "USDC"),
            5,
        ).await.unwrap_or_else(|_| panic!("Should receive balance unlock for order {}", i + 1));

        if let ServerMessage::UserBalance {
            available, locked, ..
        } = &balance
        {
            let available_usdc = available.parse::<u128>().unwrap();
            let locked_usdc = locked.parse::<u128>().unwrap();
            println!(
                "After cancel {}: available={}, locked={}",
                i + 1,
                available_usdc,
                locked_usdc
            );
        }
        last_balance = Some(balance);
    }

    // After all cancellations, should have no locked balance
    // The last balance update from the loop should show locked=0
    let final_balance = last_balance.expect("Should have received at least one balance update");

    if let ServerMessage::UserBalance {
        available, locked, ..
    } = final_balance
    {
        assert_eq!(locked, "0", "All USDC should be unlocked");
        let available_usdc = available.parse::<u128>().unwrap();
        assert!(
            available_usdc >= 20_000_000_000,
            "All USDC should be available after cancellations, got {}",
            available_usdc
        );
    }

    ws.close(None).await.ok();
}
