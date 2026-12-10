//! Customer API keys. `KEY-1` … `KEY-5`.
//!
//! ```text
//! cargo test -p backend --features test-tools --test user_bot_tests
//! ```

#![cfg(feature = "test-tools")]

use std::sync::{Mutex, Once};

use backend::auth;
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
