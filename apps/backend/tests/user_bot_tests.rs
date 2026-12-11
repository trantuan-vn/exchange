//! Customer API keys and order caps. `KEY-1` … `KEY-5`, `RISK-1` … `RISK-4`.
//!
//! ```text
//! cargo test -p backend --features test-tools --test user_bot_tests
//! ```

#![cfg(feature = "test-tools")]

use std::sync::{Mutex, Once};

use backend::auth;
use backend::errors::ExchangeError;
use backend::models::domain::{
    CommandBody, EngineRequest, OrderSource, OrderType, PlaceCommand, Side,
};
use exchange_test_utils::{helpers, TestServer};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

struct Capture;

static LOGS: Mutex<String> = Mutex::new(String::new());
static LOGGER: Capture = Capture;

impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let mut logs = LOGS.lock().expect("logs");
            logs.push_str(&record.args().to_string());
            logs.push('\n');
        }
    }

    fn flush(&self) {}
}

fn boot() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("PII_KEY", "11".repeat(32));
        std::env::set_var("PII_HMAC_KEY", "22".repeat(32));
        let _ = log::set_logger(&LOGGER);
        log::set_max_level(log::LevelFilter::Info);
    });
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_millis() as i64
}

async fn create_key(server: &TestServer, address: &str, body: Value) -> Value {
    let session = helpers::open_session(server.db(), address)
        .await
        .expect("session");
    let response = reqwest::Client::new()
        .post(server.url("/api/keys"))
        .bearer_auth(&session.token)
        .json(&body)
        .send()
        .await
        .expect("create key");
    let status = response.status();
    let text = response.text().await.expect("body");
    assert_eq!(status, 200, "{text}");
    serde_json::from_str(&text).expect("json")
}

async fn signed(
    url: &str,
    key_id: &str,
    secret: &[u8],
    body: &[u8],
) -> (u16, Value, reqwest::header::HeaderMap) {
    let timestamp = now_ms();
    let parsed = reqwest::Url::parse(url).expect("url");
    let path_and_query = match parsed.query() {
        Some(query) => format!("{}?{query}", parsed.path()),
        None => parsed.path().to_string(),
    };
    let message = auth::api_signing_string(key_id, timestamp, 5_000, "POST", &path_and_query, body);
    let signature = auth::api_sign(secret, &message);
    let response = reqwest::Client::new()
        .post(url)
        .header("x-api-key", key_id)
        .header("x-api-timestamp", timestamp.to_string())
        .header("x-api-recv-window", "5000")
        .header("x-api-sign", signature)
        .header("content-type", "application/json")
        .body(body.to_vec())
        .send()
        .await
        .expect("signed request");
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let text = response.text().await.expect("body");
    let value = serde_json::from_str(&text).unwrap_or(json!({ "raw": text }));
    (status, value, headers)
}

async fn count(server: &TestServer, sql: &str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(&server.db().postgres)
        .await
        .expect("count")
}

#[tokio::test]
async fn key_1_trade_key_cannot_withdraw() {
    boot();
    let server = TestServer::start().await.expect("server");
    let created = create_key(
        &server,
        "key-1",
        json!({
            "label": "trade",
            "can_read": true,
            "can_trade": true,
            "ip_allowlist": ["127.0.0.1/32"]
        }),
    )
    .await;
    let before = count(&server, "SELECT COUNT(*) FROM withdrawal_requests").await;
    let secret = hex::decode(created["secret"].as_str().unwrap()).unwrap();
    let body = br#"{"token":"USDC","amount":"1","destination":"x"}"#;
    let (status, value, _) = signed(
        &server.url("/api/withdrawals"),
        created["key_id"].as_str().unwrap(),
        &secret,
        body,
    )
    .await;
    assert_eq!(status, 403, "{value}");
    assert_eq!(value["code"], "API_KEY_SCOPE");
    let after = count(&server, "SELECT COUNT(*) FROM withdrawal_requests").await;
    assert_eq!(before, after);
}

#[tokio::test]
async fn key_2_command_id_is_idempotent() {
    boot();
    let server = TestServer::start().await.expect("server");
    let market = helpers::create_market_with_tokens(&server.test_db, "BTC", "USDC")
        .await
        .expect("market");
    helpers::credit(server.db(), "key-2", "USDC", 1_000_000_000_000_000)
        .await
        .expect("credit");
    let created = create_key(
        &server,
        "key-2",
        json!({
            "label": "trade",
            "can_read": false,
            "can_trade": true,
            "ip_allowlist": ["127.0.0.1/32"]
        }),
    )
    .await;
    let secret = hex::decode(created["secret"].as_str().unwrap()).unwrap();
    let key_id = created["key_id"].as_str().unwrap();
    let command_id = Uuid::new_v4();
    let body = serde_json::to_vec(&json!({
        "type": "place_order",
        "command_id": command_id,
        "market_id": market.id,
        "side": "buy",
        "order_type": "limit",
        "price": "50000000000",
        "size": "1000000"
    }))
    .unwrap();
    let (status, first, _) = signed(&server.url("/api/trade"), key_id, &secret, &body).await;
    assert_eq!(status, 200, "{first}");
    let (again_status, again, _) = signed(&server.url("/api/trade"), key_id, &secret, &body).await;
    assert_eq!(again_status, 200, "{again}");
    assert_eq!(first["order"]["id"], again["order"]["id"]);
    let account_id = first["order"]["account_id"].as_str().unwrap();
    let orders: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE account_id = $1")
        .bind(Uuid::parse_str(account_id).unwrap())
        .fetch_one(&server.db().postgres)
        .await
        .unwrap();
    assert_eq!(orders, 1);
    let source: String = sqlx::query_scalar("SELECT source FROM orders WHERE account_id = $1")
        .bind(Uuid::parse_str(account_id).unwrap())
        .fetch_one(&server.db().postgres)
        .await
        .unwrap();
    assert_eq!(source, "api");

    let mut conflict: Value = serde_json::from_slice(&body).unwrap();
    conflict["size"] = json!("2000000");
    let conflict_body = serde_json::to_vec(&conflict).unwrap();
    let (conflict_status, conflict_value, _) =
        signed(&server.url("/api/trade"), key_id, &secret, &conflict_body).await;
    assert_eq!(conflict_status, 409, "{conflict_value}");
    assert_eq!(conflict_value["code"], "COMMAND_CONFLICT");
    let orders_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE account_id = $1")
        .bind(Uuid::parse_str(account_id).unwrap())
        .fetch_one(&server.db().postgres)
        .await
        .unwrap();
    assert_eq!(orders_after, 1);
}

#[tokio::test]
async fn key_3_ip_outside_allowlist() {
    boot();
    let server = TestServer::start().await.expect("server");
    let created = create_key(
        &server,
        "key-3",
        json!({
            "label": "read",
            "can_read": true,
            "can_trade": false,
            "ip_allowlist": ["203.0.113.9/32"]
        }),
    )
    .await;
    let secret = hex::decode(created["secret"].as_str().unwrap()).unwrap();
    let (status, value, _) = signed(
        &server.url("/api/info"),
        created["key_id"].as_str().unwrap(),
        &secret,
        br#"{"type":"all_tokens"}"#,
    )
    .await;
    assert_eq!(status, 403, "{value}");
    assert_eq!(value["code"], "API_KEY_IP");
}

#[tokio::test]
async fn key_4_revoked_key_is_rejected() {
    boot();
    let server = TestServer::start().await.expect("server");
    let created = create_key(
        &server,
        "key-4",
        json!({
            "label": "read",
            "can_read": true,
            "can_trade": false,
            "ip_allowlist": []
        }),
    )
    .await;
    let secret = hex::decode(created["secret"].as_str().unwrap()).unwrap();
    let key_id = created["key_id"].as_str().unwrap();
    let body = br#"{"type":"all_tokens"}"#;
    let (status, value, _) = signed(&server.url("/api/info"), key_id, &secret, body).await;
    assert_eq!(status, 200, "{value}");

    let session = helpers::open_session(server.db(), "key-4")
        .await
        .expect("session");
    let revoke = reqwest::Client::new()
        .post(server.url(&format!(
            "/api/keys/{}/revoke",
            created["id"].as_str().unwrap()
        )))
        .bearer_auth(&session.token)
        .send()
        .await
        .expect("revoke");
    assert_eq!(revoke.status(), 200);

    let (status, value, _) = signed(&server.url("/api/info"), key_id, &secret, body).await;
    assert_eq!(status, 401, "{value}");
    assert_eq!(value["code"], "API_KEY_REVOKED");
}

#[tokio::test]
async fn key_5_create_log_omits_secret() {
    boot();
    let server = TestServer::start().await.expect("server");
    LOGS.lock().expect("logs").clear();
    let created = create_key(
        &server,
        "key-5",
        json!({
            "label": "once",
            "can_read": true,
            "can_trade": false,
            "ip_allowlist": []
        }),
    )
    .await;
    let secret = created["secret"].as_str().unwrap().to_string();
    let key_id = created["key_id"].as_str().unwrap().to_string();
    let logs = LOGS.lock().expect("logs").clone();
    assert!(logs.contains("api_key_created"), "{logs}");
    assert!(logs.contains(&key_id), "{logs}");
    assert!(!logs.contains(&secret), "log contained the secret");

    let session = helpers::open_session(server.db(), "key-5")
        .await
        .expect("session");
    let listed = reqwest::Client::new()
        .get(server.url("/api/keys"))
        .bearer_auth(&session.token)
        .send()
        .await
        .expect("list");
    let listed: Value = listed.json().await.expect("list json");
    let rendered = listed.to_string();
    assert!(!rendered.contains(&secret));
    assert!(listed["keys"][0].get("secret").is_none());

    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT secret_ciphertext FROM api_keys WHERE key_id = $1")
            .bind(&key_id)
            .fetch_one(&server.db().postgres)
            .await
            .unwrap();
    let raw = hex::decode(&secret).unwrap();
    assert_ne!(stored, raw);
    assert!(!stored.windows(raw.len()).any(|window| window == raw));
    assert!(!String::from_utf8_lossy(&stored).contains(&secret));
}

#[tokio::test]
async fn key_ws_auth_api_binds_the_account() {
    boot();
    let server = TestServer::start().await.expect("server");
    let created = create_key(
        &server,
        "key-ws",
        json!({
            "label": "socket",
            "can_read": true,
            "can_trade": false,
            "ip_allowlist": []
        }),
    )
    .await;
    let secret = hex::decode(created["secret"].as_str().unwrap()).unwrap();
    let key_id = created["key_id"].as_str().unwrap();
    let timestamp = now_ms();
    let signature = auth::api_sign(&secret, &auth::ws_signing_string(key_id, timestamp));
    let (mut socket, _) = tokio_tungstenite::connect_async(&server.ws_url)
        .await
        .expect("ws");
    socket
        .send(Message::Text(
            json!({
                "type": "auth_api",
                "key_id": key_id,
                "timestamp": timestamp,
                "signature": signature
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
    let message = loop {
        let next = tokio::time::timeout_at(deadline, socket.next())
            .await
            .expect("timed out waiting for auth_api")
            .expect("ws closed")
            .expect("ws error");
        if let Message::Text(text) = next {
            break serde_json::from_str::<Value>(&text).unwrap();
        }
    };
    assert_eq!(message["type"], "authed", "{message}");
    assert_eq!(
        message["account_id"],
        helpers::open_session(server.db(), "key-ws")
            .await
            .unwrap()
            .account_id
            .to_string()
    );
}

async fn restore_seed(server: &TestServer) {
    sqlx::query(
        "UPDATE venue_risk_caps SET
            max_order_quote = 100000000,
            max_open_orders = 50,
            max_orders_per_minute = 30,
            max_daily_loss_quote = 10000000,
            price_band_bps = 500,
            api_read_per_10s = 200,
            api_trade_per_10s = 100,
            user_bots_enabled = FALSE
         WHERE venue_id = 'internal'",
    )
    .execute(&server.db().postgres)
    .await
    .expect("restore caps");
    sqlx::query("DELETE FROM account_risk_limits")
        .execute(&server.db().postgres)
        .await
        .expect("clear customer caps");
}

async fn place(
    server: &TestServer,
    address: &str,
    market_id: &str,
    side: &str,
    price: &str,
    size: &str,
) -> (u16, Value, Uuid) {
    let session = helpers::open_session(server.db(), address)
        .await
        .expect("session");
    let command_id = Uuid::new_v4();
    let response = reqwest::Client::new()
        .post(server.url("/api/trade"))
        .bearer_auth(&session.token)
        .json(&json!({
            "type": "place_order",
            "command_id": command_id,
            "market_id": market_id,
            "side": side,
            "order_type": "limit",
            "price": price,
            "size": size
        }))
        .send()
        .await
        .expect("place");
    let status = response.status().as_u16();
    let body = response.json().await.expect("place json");
    (status, body, command_id)
}

async fn received(server: &TestServer, command_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM engine_events WHERE command_id = $1 AND state = 'received'",
    )
    .bind(command_id)
    .fetch_one(&server.db().postgres)
    .await
    .expect("received")
}

#[tokio::test]
async fn risk_1_order_above_the_cap_is_not_received() {
    boot();
    let server = TestServer::start().await.expect("server");
    restore_seed(&server).await;
    let market = helpers::create_market_with_tokens(&server.test_db, "RSK1", "USDC")
        .await
        .expect("market");
    helpers::credit(server.db(), "risk-1", "USDC", 1_000_000_000)
        .await
        .expect("credit");
    let (status, body, command_id) = place(
        &server,
        "risk-1",
        &market.id,
        "buy",
        "20000000000",
        "1000000",
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["code"], "RISK_LIMIT");
    assert_eq!(received(&server, command_id).await, 0);
}

#[tokio::test]
async fn risk_2_put_above_the_venue_cap_does_not_write() {
    boot();
    let server = TestServer::start().await.expect("server");
    restore_seed(&server).await;
    let session = helpers::open_session(server.db(), "risk-2")
        .await
        .expect("session");
    let listed = reqwest::Client::new()
        .get(server.url("/api/risk-limits"))
        .bearer_auth(&session.token)
        .send()
        .await
        .expect("get");
    let listed: Value = listed.json().await.expect("json");
    assert_eq!(listed["venue"]["max_order_quote"], "100000000");
    let response = reqwest::Client::new()
        .put(server.url("/api/risk-limits"))
        .bearer_auth(&session.token)
        .json(&json!({ "max_order_quote": "100000001" }))
        .send()
        .await
        .expect("put");
    let status = response.status();
    let body: Value = response.json().await.expect("json");
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["code"], "RISK_LIMIT");
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM account_risk_limits")
        .fetch_one(&server.db().postgres)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[tokio::test]
async fn risk_3_limit_outside_the_band_is_price_band() {
    boot();
    let server = TestServer::start().await.expect("server");
    restore_seed(&server).await;
    let market = helpers::create_market_with_tokens(&server.test_db, "RSK3", "USDC")
        .await
        .expect("market");
    helpers::credit(server.db(), "risk-3-sell", "RSK3", 2_000_000)
        .await
        .expect("base");
    helpers::credit(server.db(), "risk-3-buy", "USDC", 100_000_000)
        .await
        .expect("quote");
    let (sell_status, sell_body, _) = place(
        &server,
        "risk-3-sell",
        &market.id,
        "sell",
        "1000000000",
        "1000000",
    )
    .await;
    assert_eq!(sell_status, 200, "{sell_body}");
    let (buy_status, buy_body, _) = place(
        &server,
        "risk-3-buy",
        &market.id,
        "buy",
        "1000000000",
        "1000000",
    )
    .await;
    assert_eq!(buy_status, 200, "{buy_body}");
    let (status, body, command_id) = place(
        &server,
        "risk-3-buy",
        &market.id,
        "buy",
        "2000000000",
        "1000000",
    )
    .await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["code"], "PRICE_BAND");
    assert_eq!(received(&server, command_id).await, 0);
}

#[tokio::test]
async fn daily_loss_blocks_a_new_user_bot_order_only() {
    boot();
    let server = TestServer::start().await.expect("server");
    restore_seed(&server).await;
    let market = helpers::create_market_with_tokens(&server.test_db, "LOSS", "USDC")
        .await
        .expect("market");
    let account_id = helpers::credit(server.db(), "risk-loss", "USDC", 100_000_000)
        .await
        .expect("credit");
    sqlx::query(
        "INSERT INTO user_bot_pnl (
            id, account_id, bot_id, trade_id, side, base_amount, quote_amount,
            fee_quote, tax_quote, closed_quote_pnl, at
        ) VALUES ($1, $2, NULL, $3, 'sell', 1, 100, 0, 0, -10000000, CURRENT_TIMESTAMP)",
    )
    .bind(Uuid::new_v4())
    .bind(account_id)
    .bind(Uuid::new_v4())
    .execute(&server.db().postgres)
    .await
    .expect("pnl");

    let command_id = Uuid::new_v4();
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    server
        .test_engine
        .engine_tx
        .send(EngineRequest::Place(PlaceCommand {
            command_id,
            account_id,
            order_id: Uuid::new_v4(),
            market_id: market.id.clone(),
            side: Side::Buy,
            order_type: OrderType::Limit,
            price: 1_000_000_000,
            size: 1_000_000,
            request: CommandBody::Place {
                market_id: market.id.clone(),
                side: Side::Buy,
                order_type: OrderType::Limit,
                price: "1000000000".to_string(),
                size: "1000000".to_string(),
            },
            ip: None,
            device_id: None,
            source: Some(OrderSource::UserBot),
            response_tx: Some(response_tx),
        }))
        .await
        .expect("send");
    let error = response_rx.await.expect("reply").expect_err("rejected");
    assert!(matches!(error, ExchangeError::DailyLoss), "{error}");
    assert_eq!(received(&server, command_id).await, 0);

    let (status, body, ui_command) = place(
        &server,
        "risk-loss",
        &market.id,
        "buy",
        "1000000000",
        "1000000",
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(received(&server, ui_command).await, 1);
}

#[tokio::test]
async fn user_bots_enabled_needs_two_staff() {
    boot();
    let server = TestServer::start().await.expect("server");
    let actor_a = Uuid::new_v4();
    let actor_b = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO staff_members (id, venue_id, display_name, is_system)
         VALUES ($1, 'internal', 'actor-a', FALSE), ($2, 'internal', 'actor-b', FALSE)",
    )
    .bind(actor_a)
    .bind(actor_b)
    .execute(&server.db().postgres)
    .await
    .expect("staff");
    let same =
        backend::ops::set_user_bots_enabled(server.db(), actor_a, actor_a, true, "alone").await;
    assert!(matches!(same, Err(ExchangeError::SelfApproval)));
    backend::ops::set_user_bots_enabled(server.db(), actor_a, actor_b, true, "open")
        .await
        .expect("enable");
    let controls: bool = sqlx::query_scalar(
        "SELECT user_bots_enabled FROM venue_controls WHERE venue_id = 'internal'",
    )
    .fetch_one(&server.db().postgres)
    .await
    .unwrap();
    let caps: bool = sqlx::query_scalar(
        "SELECT user_bots_enabled FROM venue_risk_caps WHERE venue_id = 'internal'",
    )
    .fetch_one(&server.db().postgres)
    .await
    .unwrap();
    assert!(controls);
    assert!(caps);
    let audits: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_log WHERE action = 'user_bots_enabled' AND actor_staff_id = $1",
    )
    .bind(actor_a)
    .fetch_one(&server.db().postgres)
    .await
    .unwrap();
    assert_eq!(audits, 1);
}
