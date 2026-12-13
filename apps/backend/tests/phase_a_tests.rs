//! Phase A completion scenarios: ledger, crash recovery, isolation, market cap, cancel priority.

use std::time::Duration;

use backend::auth::{self, sign_personal};
use backend::db::account_id_for;
use backend::engine::command::invariant_rows;
use backend::engine::scheduler::Scheduler;
use backend::engine::MatchingEngine;
use backend::models::domain::{
    CommandBody, EngineEvent, EngineRequest, OrderStatus, OrderType, PlaceCommand, Side,
};
use exchange_test_utils::{helpers, TestDb, TestEngine, TestServer};
use futures::{SinkExt, StreamExt};
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::sync::{broadcast, mpsc};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

fn place_request(
    account_id: Uuid,
    market_id: &str,
    side: Side,
    order_type: OrderType,
    price: u128,
    size: u128,
) -> (Uuid, EngineRequest) {
    let command_id = Uuid::new_v4();
    let request = CommandBody::Place {
        market_id: market_id.to_string(),
        side,
        order_type,
        price: price.to_string(),
        size: size.to_string(),
    };
    let command = PlaceCommand {
        command_id,
        account_id,
        order_id: Uuid::new_v4(),
        market_id: market_id.to_string(),
        side,
        order_type,
        price,
        size,
        request,
        ip: None,
        device_id: None,
        source: None,
        response_tx: None,
    };
    (command_id, EngineRequest::Place(command))
}

fn tag_of(request: &EngineRequest) -> &str {
    match request {
        EngineRequest::Place(command) => command.market_id.as_str(),
        EngineRequest::Cancel(command) => match &command.request {
            CommandBody::Cancel { order_id } => order_id.as_str(),
            _ => "",
        },
        EngineRequest::CancelAll(_) => "cancel_all",
        EngineRequest::DropResting { .. } => "drop_resting",
    }
}

#[test]
fn cancel_priority_does_not_jump_another_account() {
    let account_a = Uuid::new_v4();
    let account_b = Uuid::new_v4();
    let mut scheduler = Scheduler::default();
    let (_, place_a) = place_request(
        account_a,
        "placeA",
        Side::Buy,
        OrderType::Limit,
        1000,
        1_000_000,
    );
    let (_, place_b) = place_request(
        account_b,
        "placeB",
        Side::Buy,
        OrderType::Limit,
        1000,
        1_000_000,
    );
    scheduler.push(place_a);
    scheduler.push(place_b);
    scheduler.push(EngineRequest::Cancel(
        backend::models::domain::CancelCommand {
            command_id: Uuid::new_v4(),
            account_id: account_a,
            order_id: Uuid::new_v4(),
            request: CommandBody::Cancel {
                order_id: "cancelA".to_string(),
            },
            ip: None,
            device_id: None,
            response_tx: None,
        },
    ));
    let got: Vec<String> = std::iter::from_fn(|| scheduler.pop())
        .map(|request| tag_of(&request).to_string())
        .collect();
    assert_eq!(
        got,
        vec![
            "placeB".to_string(),
            "cancelA".to_string(),
            "placeA".to_string()
        ]
    );
}

#[tokio::test]
async fn cancel_already_queued_frees_balance_before_the_later_place() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "PRI", "USDC")
        .await
        .expect("market");
    let engine = TestEngine::new_with_users(&test_db, false).await;
    helpers::credit(&test_db.db, "tight", "USDC", 15)
        .await
        .expect("credit");
    let account = account_id_for("tight");

    let resting = TestEngine::create_order(
        "tight",
        &market.id,
        Side::Buy,
        OrderType::Limit,
        1000,
        1_000_000,
    );
    let resting_id = resting.id;
    engine.place_order(resting).await.expect("resting buy");

    let (place_tx, place_rx) = tokio::sync::oneshot::channel();
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
    let command_id = Uuid::new_v4();
    let request = CommandBody::Place {
        market_id: market.id.clone(),
        side: Side::Buy,
        order_type: OrderType::Limit,
        price: "1000".to_string(),
        size: "1000000".to_string(),
    };
    engine
        .engine_tx
        .try_send(EngineRequest::Place(PlaceCommand {
            command_id,
            account_id: account,
            order_id: Uuid::new_v4(),
            market_id: market.id.clone(),
            side: Side::Buy,
            order_type: OrderType::Limit,
            price: 1000,
            size: 1_000_000,
            request,
            ip: None,
            device_id: None,
            source: None,
            response_tx: Some(place_tx),
        }))
        .expect("queue place");
    engine
        .engine_tx
        .try_send(EngineRequest::Cancel(
            backend::models::domain::CancelCommand {
                command_id: Uuid::new_v4(),
                account_id: account,
                order_id: resting_id,
                request: CommandBody::Cancel {
                    order_id: resting_id.to_string(),
                },
                ip: None,
                device_id: None,
                response_tx: Some(cancel_tx),
            },
        ))
        .expect("queue cancel");

    cancel_rx
        .await
        .expect("cancel reply")
        .expect("cancel should run first");
    place_rx
        .await
        .expect("place reply")
        .expect("later place uses the unlocked balance");
}

#[tokio::test]
async fn market_buy_stops_at_the_slippage_cap() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "CAP", "USDC")
        .await
        .expect("market");
    let engine = TestEngine::new(&test_db).await;
    helpers::credit(&test_db.db, "seller1", "CAP", 20_000_000)
        .await
        .expect("seller1");
    helpers::credit(&test_db.db, "seller2", "CAP", 20_000_000)
        .await
        .expect("seller2");
    helpers::credit(&test_db.db, "buyer", "USDC", 1_000_000_000)
        .await
        .expect("buyer");
    engine
        .place_order(TestEngine::create_order(
            "seller1",
            &market.id,
            Side::Sell,
            OrderType::Limit,
            1_000_000,
            10_000_000,
        ))
        .await
        .expect("inside");
    engine
        .place_order(TestEngine::create_order(
            "seller2",
            &market.id,
            Side::Sell,
            OrderType::Limit,
            1_100_000,
            10_000_000,
        ))
        .await
        .expect("outside");
    let placed = engine
        .place_order(TestEngine::create_order(
            "buyer",
            &market.id,
            Side::Buy,
            OrderType::Market,
            2_000_000,
            15_000_000,
        ))
        .await
        .expect("market buy");
    assert_eq!(placed.trades.len(), 1);
    assert_eq!(placed.trades[0].price, "1000000");
    assert_eq!(placed.order.status, OrderStatus::Filled);
    let open = test_db.db.list_open_orders().await.expect("open");
    assert!(open
        .iter()
        .all(|order| order.order_type != OrderType::Market));
    assert!(open
        .iter()
        .any(|order| order.account_id == account_id_for("seller2")));
    let buyer = test_db
        .db
        .get_balance(account_id_for("buyer"), "USDC")
        .await
        .expect("balance");
    assert_eq!(buyer.locked, 0);
}

#[tokio::test]
async fn ledger_stays_balanced_and_a_better_price_refunds_quote() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "LED", "USDC")
        .await
        .expect("market");
    let engine = TestEngine::new(&test_db).await;
    helpers::credit(&test_db.db, "seller", "LED", 1_000_000)
        .await
        .expect("seller base");
    let seller = account_id_for("seller");
    let buyer = account_id_for("buyer");
    let before = test_db.db.get_balance(buyer, "USDC").await.expect("before");
    engine
        .place_order(TestEngine::create_order(
            "seller",
            &market.id,
            Side::Sell,
            OrderType::Limit,
            1_000_000,
            1_000_000,
        ))
        .await
        .expect("ask");
    engine
        .place_order(TestEngine::create_order(
            "buyer",
            &market.id,
            Side::Buy,
            OrderType::Limit,
            2_000_000,
            1_000_000,
        ))
        .await
        .expect("bid");
    assert!(invariant_rows(&test_db.db)
        .await
        .expect("invariants")
        .is_empty());
    let after = test_db.db.get_balance(buyer, "USDC").await.expect("after");
    let pay = 1_000_000u128 * 1_000_000 / 100_000_000;
    assert_eq!(after.locked, 0);
    assert_eq!(before.available - after.available, pay);
    let seller_base = test_db.db.get_balance(seller, "BTC").await.ok();
    let _ = seller_base;

    let id: i64 = sqlx::query_scalar("SELECT id FROM ledger_entries LIMIT 1")
        .fetch_one(&test_db.db.postgres)
        .await
        .expect("line");
    sqlx::query("DELETE FROM ledger_entries WHERE id = $1")
        .bind(id)
        .execute(&test_db.db.postgres)
        .await
        .expect("delete");
    let broken = invariant_rows(&test_db.db).await.expect("invariants");
    assert!(
        !broken.is_empty(),
        "deleting a line must show up in the invariant query"
    );
}

#[tokio::test]
async fn orderbook_best_size_matches_the_resting_order() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "DEP", "USDC")
        .await
        .expect("market");
    let engine = TestEngine::new(&test_db).await;
    helpers::credit(&test_db.db, "seller", "DEP", 4_000_000)
        .await
        .expect("seller base");
    engine
        .place_order(TestEngine::create_order(
            "seller",
            &market.id,
            Side::Sell,
            OrderType::Limit,
            1_000_000,
            4_000_000,
        ))
        .await
        .expect("rest");
    let body = backend::metrics::encode();
    let line = body
        .lines()
        .find(|line| {
            line.starts_with("orderbook_best_size")
                && line.contains("DEP/USDC")
                && line.contains("sell")
        })
        .unwrap_or_else(|| panic!("missing gauge in {body}"));
    let value = line
        .split_whitespace()
        .last()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert_eq!(value, 4_000_000.0);
}

#[tokio::test]
async fn personal_sign_opens_a_session_and_a_bad_byte_is_rejected() {
    let server = TestServer::start().await.expect("server");
    let secret =
        hex::decode("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
    let (address, _) = sign_personal(&secret, "address").unwrap();
    let nonce = Uuid::new_v4().to_string();
    let issued_at = chrono::Utc::now().timestamp_millis();
    let message = auth::session_message(&address, &nonce, issued_at);
    let (_, signature) = sign_personal(&secret, &message).unwrap();
    let client = reqwest::Client::new();
    let response = client
        .post(server.url("/api/session"))
        .json(&json!({
            "signing_address": address,
            "nonce": nonce,
            "issued_at": issued_at,
            "signature": signature
        }))
        .send()
        .await
        .expect("session");
    assert_eq!(
        response.status(),
        200,
        "{}",
        response.text().await.unwrap_or_default()
    );

    let mut bad = signature.clone();
    let flipped = if bad.ends_with('0') { '1' } else { '0' };
    bad.pop();
    bad.push(flipped);
    let response = client
        .post(server.url("/api/session"))
        .json(&json!({
            "signing_address": address,
            "nonce": Uuid::new_v4().to_string(),
            "issued_at": issued_at,
            "signature": bad
        }))
        .send()
        .await
        .expect("bad session");
    assert_eq!(response.status(), 401);
    let body: serde_json::Value = response.json().await.expect("error json");
    assert_eq!(body["code"], "BAD_SIGNATURE");
}

#[tokio::test]
async fn two_accounts_cannot_read_each_other_and_the_public_tape_has_no_ids() {
    let server = TestServer::start().await.expect("server");
    let market = helpers::create_market_with_tokens(&server.test_db, "ISO", "USDC")
        .await
        .expect("market");
    helpers::credit(server.db(), "alice", "USDC", 1_000_000_000_000)
        .await
        .expect("alice");
    helpers::credit(server.db(), "bob", "ISO", 10_000_000)
        .await
        .expect("bob");
    let alice = helpers::open_session(server.db(), "alice")
        .await
        .expect("alice session");
    let bob = helpers::open_session(server.db(), "bob")
        .await
        .expect("bob session");
    let client = reqwest::Client::new();

    let ok = client
        .post(server.url("/api/user"))
        .bearer_auth(&alice.token)
        .json(&json!({"type": "balances"}))
        .send()
        .await
        .expect("alice balances");
    assert_eq!(ok.status(), 200);

    let forbidden = client
        .post(server.url("/api/user"))
        .bearer_auth(&bob.token)
        .json(&json!({"type": "balances", "account_id": alice.account_id}))
        .send()
        .await
        .expect("bob reads alice");
    assert_eq!(forbidden.status(), 403);
    let body: serde_json::Value = forbidden.json().await.expect("forbidden json");
    assert_eq!(body["code"], "FORBIDDEN");

    let (mut socket, _) = tokio_tungstenite::connect_async(&server.ws_url)
        .await
        .expect("ws");
    socket
        .send(Message::Text(
            json!({"type": "auth", "token": bob.token})
                .to_string()
                .into(),
        ))
        .await
        .expect("auth");
    socket
        .send(Message::Text(
            json!({
                "type": "subscribe",
                "channel": "user_balances",
                "account_id": alice.account_id
            })
            .to_string()
            .into(),
        ))
        .await
        .expect("subscribe");
    let mut saw_forbidden = false;
    for _ in 0..4 {
        let message = tokio::time::timeout(Duration::from_secs(2), socket.next())
            .await
            .expect("timeout")
            .expect("closed")
            .expect("ws");
        if let Message::Text(text) = message {
            let value: serde_json::Value = serde_json::from_str(&text).expect("json");
            if value["code"] == "FORBIDDEN" {
                saw_forbidden = true;
                break;
            }
        }
    }
    assert!(
        saw_forbidden,
        "subscribing to another account must be forbidden"
    );

    let (mut tape, _) = tokio_tungstenite::connect_async(&server.ws_url)
        .await
        .expect("tape");
    tape.send(Message::Text(
        json!({"type": "subscribe", "channel": "trades", "market_id": market.id})
            .to_string()
            .into(),
    ))
    .await
    .expect("tape subscribe");

    let sell = client
        .post(server.url("/api/trade"))
        .bearer_auth(&bob.token)
        .json(&json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": market.id,
            "side": "sell",
            "order_type": "limit",
            "price": "1000000",
            "size": "1000000"
        }))
        .send()
        .await
        .expect("sell")
        .text()
        .await
        .unwrap();
    assert!(sell.contains("place_order"), "{sell}");
    let buy = client
        .post(server.url("/api/trade"))
        .bearer_auth(&alice.token)
        .json(&json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": market.id,
            "side": "buy",
            "order_type": "limit",
            "price": "1000000",
            "size": "1000000"
        }))
        .send()
        .await
        .expect("buy")
        .text()
        .await
        .unwrap();
    assert!(buy.contains("place_order"), "{buy}");

    let mut public_trade = None;
    for _ in 0..8 {
        let message = tokio::time::timeout(Duration::from_secs(2), tape.next())
            .await
            .expect("timeout")
            .expect("closed")
            .expect("ws");
        if let Message::Text(text) = message {
            let value: serde_json::Value = serde_json::from_str(&text).expect("json");
            if value["type"] == "trade" {
                public_trade = Some(text.to_string());
                break;
            }
        }
    }
    let public_trade = public_trade.expect("public trade");
    assert!(!public_trade.contains(&alice.account_id.to_string()));
    assert!(!public_trade.contains(&bob.account_id.to_string()));
    assert!(!public_trade.contains("account_id"));
}

#[cfg(not(feature = "test-tools"))]
#[tokio::test]
async fn production_router_has_no_faucet() {
    let server = TestServer::start().await.expect("server");
    let client = reqwest::Client::new();
    for path in ["/api/drip", "/api/admin"] {
        let response = client
            .post(server.url(path))
            .json(&json!({"type": "faucet", "token_ticker": "USDC", "amount": "1"}))
            .send()
            .await
            .expect("request");
        assert_eq!(response.status(), 404, "{path}");
    }
}

#[cfg(feature = "test-tools")]
#[tokio::test]
async fn faucet_credits_available_against_opening() {
    let server = TestServer::start().await.expect("server");
    helpers::create_token(&server.test_db, "USDC", 6, "USD Coin")
        .await
        .expect("token");
    let client = reqwest::Client::new();
    let response = client
        .post(server.url("/api/admin"))
        .json(&json!({
            "type": "faucet",
            "signing_address": "faucet-user",
            "token_ticker": "USDC",
            "amount": "42"
        }))
        .send()
        .await
        .expect("faucet");
    assert_eq!(
        response.status(),
        200,
        "{}",
        response.text().await.unwrap_or_default()
    );
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        r#"
        SELECT account::text, debit::text, credit::text
        FROM ledger_entries
        WHERE business_code = 'faucet' AND token_ticker = 'USDC'
        ORDER BY account::text
        "#,
    )
    .fetch_all(&server.db().postgres)
    .await
    .expect("lines");
    assert_eq!(rows.len(), 2);
    let debits: i128 = rows
        .iter()
        .map(|(_, debit, _)| debit.parse::<i128>().unwrap())
        .sum();
    let credits: i128 = rows
        .iter()
        .map(|(_, _, credit)| credit.parse::<i128>().unwrap())
        .sum();
    assert_eq!(debits, credits);
    assert!(rows.iter().any(|(account, _, _)| account == "opening"));
    assert!(rows
        .iter()
        .any(|(account, _, _)| account == "client_available"));
    let balance = server
        .db()
        .get_balance(account_id_for("faucet-user"), "USDC")
        .await
        .expect("balance");
    assert_eq!(balance.available, 42);
    assert_eq!(balance.locked, 0);
}

#[cfg(feature = "test-tools")]
async fn spawn_fault_child(test_db: &TestDb, fault: &str) -> (tokio::process::Child, String) {
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_fault_child"))
        .env("PG_URL", &test_db.postgres_url)
        .env("CH_URL", &test_db.clickhouse_url)
        .env("ENGINE_FAULT", fault)
        .env("PORT", "0")
        .env("RUST_LOG", "error")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn fault child");
    let stdout = child.stdout.take().expect("stdout");
    let mut lines = tokio::io::BufReader::new(stdout).lines();
    let ready = tokio::time::timeout(Duration::from_secs(30), lines.next_line())
        .await
        .expect("child did not become ready")
        .expect("stdout")
        .unwrap_or_default();
    assert!(ready.starts_with("READY "), "child said {ready}");
    let addr = ready.trim_start_matches("READY ").trim().to_string();
    (child, format!("http://{addr}"))
}

#[cfg(feature = "test-tools")]
async fn start_engine(db: backend::db::Db) -> mpsc::Sender<EngineRequest> {
    let (tx, rx) = mpsc::channel(16);
    let (events, _) = broadcast::channel::<EngineEvent>(16);
    let engine = MatchingEngine::new(db, rx, events);
    tokio::spawn(async move {
        engine.run().await;
    });
    tx
}

#[cfg(feature = "test-tools")]
async fn command_lines(db: &backend::db::Db, command_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries WHERE command_id = $1")
        .bind(command_id)
        .fetch_one(&db.postgres)
        .await
        .expect("count")
}

#[cfg(feature = "test-tools")]
#[tokio::test]
async fn kill_after_commit_keeps_the_fill_and_replay_is_idempotent() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "KIL", "USDC")
        .await
        .expect("market");
    helpers::credit(&test_db.db, "maker", "KIL", 10_000_000)
        .await
        .expect("maker");
    helpers::credit(&test_db.db, "taker", "USDC", 5_000_000_000)
        .await
        .expect("taker");
    let tx = start_engine(test_db.db.clone()).await;
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    let (_, mut request) = place_request(
        account_id_for("maker"),
        &market.id,
        Side::Sell,
        OrderType::Limit,
        50_000_000_000,
        10_000_000,
    );
    if let EngineRequest::Place(command) = &mut request {
        command.response_tx = Some(response_tx);
    }
    tx.send(request).await.expect("send resting");
    let resting = response_rx.await.expect("reply").expect("resting sell");
    let resting_id = Uuid::parse_str(&resting.order.id).unwrap();
    drop(tx);
    tokio::time::sleep(Duration::from_millis(100)).await;

    let (mut child, base) = spawn_fault_child(&test_db, "after_commit").await;
    let command_id = Uuid::new_v4();
    let client = reqwest::Client::new();
    let _ = client
        .post(format!("{base}/api/trade"))
        .bearer_auth(
            helpers::open_session(&test_db.db, "taker")
                .await
                .expect("session")
                .token,
        )
        .json(&json!({
            "type": "place_order",
            "command_id": command_id,
            "market_id": market.id,
            "side": "buy",
            "order_type": "limit",
            "price": "50000000000",
            "size": "4000000"
        }))
        .send()
        .await;
    let status = tokio::time::timeout(Duration::from_secs(10), child.wait())
        .await
        .expect("child stayed up")
        .expect("wait");
    assert!(!status.success());

    let sell = test_db
        .db
        .find_order(resting_id)
        .await
        .expect("order")
        .expect("row");
    assert_eq!(sell.filled_size, 4_000_000);
    assert_eq!(sell.status, OrderStatus::PartiallyFilled);
    assert!(invariant_rows(&test_db.db)
        .await
        .expect("invariants")
        .is_empty());
    let lines = command_lines(&test_db.db, command_id).await;
    assert!(lines > 0);

    let tx = start_engine(test_db.db.clone()).await;
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    tx.send(EngineRequest::Place(PlaceCommand {
        command_id,
        account_id: account_id_for("taker"),
        order_id: Uuid::new_v4(),
        market_id: market.id.clone(),
        side: Side::Buy,
        order_type: OrderType::Limit,
        price: 50_000_000_000,
        size: 4_000_000,
        request: CommandBody::Place {
            market_id: market.id,
            side: Side::Buy,
            order_type: OrderType::Limit,
            price: "50000000000".to_string(),
            size: "4000000".to_string(),
        },
        ip: None,
        device_id: None,
        source: None,
        response_tx: Some(response_tx),
    }))
    .await
    .expect("replay send");
    response_rx
        .await
        .expect("replay reply")
        .expect("stored success");
    assert_eq!(command_lines(&test_db.db, command_id).await, lines);
    let again = test_db
        .db
        .find_order(resting_id)
        .await
        .expect("order")
        .expect("row");
    assert_eq!(again.filled_size, 4_000_000);
}

#[cfg(feature = "test-tools")]
#[tokio::test]
async fn kill_after_received_replays_once() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "RCV", "USDC")
        .await
        .expect("market");
    helpers::credit(&test_db.db, "buyer", "USDC", 5_000_000_000)
        .await
        .expect("credit");
    let (mut child, base) = spawn_fault_child(&test_db, "after_received").await;
    let command_id = Uuid::new_v4();
    let client = reqwest::Client::new();
    let _ = client
        .post(format!("{base}/api/trade"))
        .bearer_auth(
            helpers::open_session(&test_db.db, "buyer")
                .await
                .expect("session")
                .token,
        )
        .json(&json!({
            "type": "place_order",
            "command_id": command_id,
            "market_id": market.id,
            "side": "buy",
            "order_type": "limit",
            "price": "50000000000",
            "size": "1000000"
        }))
        .send()
        .await;
    let status = tokio::time::timeout(Duration::from_secs(10), child.wait())
        .await
        .expect("child stayed up")
        .expect("wait");
    assert!(!status.success());
    assert_eq!(command_lines(&test_db.db, command_id).await, 0);

    let tx = start_engine(test_db.db.clone()).await;
    let buyer = account_id_for("buyer");
    let reserve = 50_000_000_000u128 * 1_000_000 / 100_000_000;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut balance = test_db
        .db
        .get_balance(buyer, "USDC")
        .await
        .expect("balance");
    while balance.locked != reserve && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
        balance = test_db
            .db
            .get_balance(buyer, "USDC")
            .await
            .expect("balance");
    }
    assert_eq!(balance.locked, reserve);
    let lines = command_lines(&test_db.db, command_id).await;
    assert!(lines > 0);

    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    tx.send(EngineRequest::Place(PlaceCommand {
        command_id,
        account_id: buyer,
        order_id: Uuid::new_v4(),
        market_id: market.id.clone(),
        side: Side::Buy,
        order_type: OrderType::Limit,
        price: 50_000_000_000,
        size: 1_000_000,
        request: CommandBody::Place {
            market_id: market.id,
            side: Side::Buy,
            order_type: OrderType::Limit,
            price: "50000000000".to_string(),
            size: "1000000".to_string(),
        },
        ip: None,
        device_id: None,
        source: None,
        response_tx: Some(response_tx),
    }))
    .await
    .expect("replay");
    response_rx.await.expect("reply").expect("idempotent");
    assert_eq!(command_lines(&test_db.db, command_id).await, lines);
}
