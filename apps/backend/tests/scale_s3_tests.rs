//! Scale step 3: fence epoch, standby gate, unchanged command_id, unknown outcome.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use backend::db::account_id_for;
use backend::edge::{self, OUTCOME_WAIT};
use backend::engine::fence::{self, holder_name};
use backend::engine::seq::{self, contiguous};
use backend::engine::EngineOptions;
use backend::errors::ExchangeError;
use backend::models::domain::{CommandBody, EngineRequest, OrderType, PlaceCommand, Side};
use exchange_test_utils::{helpers, TestDb, TestEngine};
use serde_json::json;
use tokio::sync::oneshot;
use uuid::Uuid;

async fn engine(test_db: &TestDb, options: EngineOptions) -> TestEngine {
    TestEngine::with_options(test_db, false, options).await
}

#[tokio::test]
async fn old_epoch_cannot_commit_after_promote() {
    let test_db = TestDb::setup().await.expect("db");
    let held = fence::try_acquire(
        &test_db.db.postgres,
        "holder-a",
        Arc::new(std::sync::atomic::AtomicI64::new(0)),
        Arc::new(tokio::sync::Notify::new()),
    )
    .await
    .expect("acquire")
    .expect("holder");
    let seen = held.epoch();
    let promoted = fence::promote(&test_db.db.postgres, "holder-b", seen)
        .await
        .expect("promote")
        .expect("new epoch");
    assert!(promoted > seen);
    let mut tx = test_db.db.begin_transaction().await.expect("tx");
    let lost = fence::lock_epoch(&mut tx, seen).await;
    assert!(lost.is_err(), "old epoch must not commit");
    drop(tx);
    let mut next = test_db.db.begin_transaction().await.expect("tx");
    let epoch = fence::lock_epoch(&mut next, promoted)
        .await
        .expect("new holder epoch");
    assert_eq!(epoch, promoted);
    next.rollback().await.expect("rollback");
    held.release().await;
}

#[tokio::test]
async fn standby_does_not_open_the_command_gate() {
    let test_db = TestDb::setup().await.expect("db");
    let held = fence::try_acquire(
        &test_db.db.postgres,
        "holder-live",
        Arc::new(std::sync::atomic::AtomicI64::new(0)),
        Arc::new(tokio::sync::Notify::new()),
    )
    .await
    .expect("acquire")
    .expect("holder");
    let accepting = Arc::new(AtomicBool::new(true));
    let engine = engine(
        &test_db,
        EngineOptions {
            accepting: Arc::clone(&accepting),
            ..EngineOptions::default()
        },
    )
    .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(!accepting.load(Ordering::SeqCst));
    let market = helpers::create_market_with_tokens(&test_db, "S3S", "USDC")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s3-standby")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s3-standby", "USDC", 1_000_000)
        .await
        .expect("credit");
    let (response_tx, response_rx) = oneshot::channel();
    let command_id = Uuid::new_v4();
    engine
        .engine_tx
        .send(EngineRequest::Place(PlaceCommand {
            command_id,
            account_id: account_id_for("s3-standby"),
            order_id: Uuid::new_v4(),
            market_id: market.id.clone(),
            side: Side::Buy,
            order_type: OrderType::Limit,
            price: 1000,
            size: 1,
            request: CommandBody::Place {
                market_id: market.id,
                side: Side::Buy,
                order_type: OrderType::Limit,
                price: "1000".to_string(),
                size: "1".to_string(),
            },
            ip: None,
            device_id: None,
            source: None,
            response_tx: Some(response_tx),
        }))
        .await
        .expect("queued");
    let timed = tokio::time::timeout(Duration::from_millis(300), response_rx).await;
    assert!(timed.is_err(), "standby answered a command");
    held.release().await;
}

#[tokio::test]
async fn command_id_is_not_replaced_and_unknown_outcome_is_not_a_failure() {
    let id = Uuid::new_v4();
    let body = json!({
        "type": "place_order",
        "command_id": id,
        "market_id": "BTC/USDC",
        "side": "buy",
        "order_type": "limit",
        "price": "1",
        "size": "1"
    });
    let account = Uuid::new_v4();
    let forwarded = edge::prepare_forward(body.clone(), account);
    assert_eq!(edge::command_id_of(&forwarded), Some(id));
    assert_eq!(forwarded.get("command_id"), body.get("command_id"));
    assert_ne!(OUTCOME_WAIT, Duration::from_millis(0));

    let test_db = TestDb::setup().await.expect("db");
    let missing = edge::wait_stored(&test_db.db, Uuid::new_v4(), Duration::from_millis(40))
        .await
        .expect_err("no row");
    assert!(matches!(missing, ExchangeError::OutcomeUnknown));
    assert_eq!(missing.error_code(), "OUTCOME_UNKNOWN");
    assert_eq!(missing.to_string(), "Outcome is not yet known");

    let engine = engine(&test_db, EngineOptions::default()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let market = helpers::create_market_with_tokens(&test_db, "S3C", "USDC")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s3-cmd")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s3-cmd", "USDC", 1_000_000)
        .await
        .expect("credit");
    let (response_tx, response_rx) = oneshot::channel();
    let command_id = Uuid::new_v4();
    engine
        .engine_tx
        .send(EngineRequest::Place(PlaceCommand {
            command_id,
            account_id: account_id_for("s3-cmd"),
            order_id: Uuid::new_v4(),
            market_id: market.id.clone(),
            side: Side::Buy,
            order_type: OrderType::Limit,
            price: 1000,
            size: 1_000_000,
            request: CommandBody::Place {
                market_id: market.id.clone(),
                side: Side::Buy,
                order_type: OrderType::Limit,
                price: "1000".to_string(),
                size: "1000000".to_string(),
            },
            ip: None,
            device_id: None,
            source: None,
            response_tx: Some(response_tx),
        }))
        .await
        .expect("send");
    response_rx.await.expect("reply").expect("placed");
    let stored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM market_seq WHERE command_id = $1")
        .bind(command_id)
        .fetch_one(&test_db.db.postgres)
        .await
        .expect("count");
    assert_eq!(stored, 1);
    let outcome = edge::wait_stored(&test_db.db, command_id, Duration::from_millis(50))
        .await
        .expect("stored");
    assert_eq!(outcome.state, "committed");
}

#[tokio::test]
async fn bus_failure_keeps_the_committed_order() {
    let test_db = TestDb::setup().await.expect("db");
    let engine = engine(
        &test_db,
        EngineOptions {
            fail_bus: true,
            ..EngineOptions::default()
        },
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let market = helpers::create_market_with_tokens(&test_db, "S3B", "USDC")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s3-bus")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s3-bus", "USDC", 1_000_000)
        .await
        .expect("credit");
    let (response_tx, response_rx) = oneshot::channel();
    let command_id = Uuid::new_v4();
    engine
        .engine_tx
        .send(EngineRequest::Place(PlaceCommand {
            command_id,
            account_id: account_id_for("s3-bus"),
            order_id: Uuid::new_v4(),
            market_id: market.id.clone(),
            side: Side::Buy,
            order_type: OrderType::Limit,
            price: 1000,
            size: 1_000_000,
            request: CommandBody::Place {
                market_id: market.id,
                side: Side::Buy,
                order_type: OrderType::Limit,
                price: "1000".to_string(),
                size: "1000000".to_string(),
            },
            ip: None,
            device_id: None,
            source: None,
            response_tx: Some(response_tx),
        }))
        .await
        .expect("send");
    response_rx.await.expect("reply").expect("placed");
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM market_seq WHERE command_id = $1")
        .bind(command_id)
        .fetch_one(&test_db.db.postgres)
        .await
        .expect("seq");
    assert_eq!(rows, 1);
}

#[test]
fn identity_and_seq_window() {
    assert!(edge::allows_identity("vn", Some("spiffe://vn/sa/edge-api")));
    assert!(!edge::allows_identity("vn", Some("spiffe://vn/sa/edge-ws")));
    assert!(!edge::allows_identity("vn", None));
    assert!(!edge::allows_identity(
        "vn",
        Some("spiffe://other/sa/edge-api")
    ));
    assert!(contiguous(4, &[5, 6, 7]));
    assert!(!contiguous(4, &[5, 7]));
    assert_eq!(edge::jitter_delay_ms(0, 0.0), 0);
    assert!(edge::jitter_delay_ms(0, 0.5) < 5_000);
    assert!(edge::jitter_delay_ms(1, 0.999) < 10_000);
    assert!(edge::jitter_delay_ms(8, 0.999) <= 30_000);
    let _ = (seq::empty_apply(), holder_name());
}
