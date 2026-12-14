//! Scale step 2: one task per market, account queue, cancel priority, shared quote.

use std::sync::Arc;
use std::time::Duration;

use backend::db::account_id_for;
use backend::engine::queue::QueueLimits;
use backend::engine::{market_task_id, EngineOptions};
use backend::errors::ExchangeError;
use backend::models::api::{OrderCancelled, OrderPlaced};
use backend::models::domain::{
    CancelCommand, CommandBody, EngineRequest, OrderType, PlaceCommand, Side,
};
use exchange_test_utils::{helpers, TestDb, TestEngine};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

fn limits(customer: usize, market: usize) -> QueueLimits {
    QueueLimits {
        customer_places: customer,
        house_places: 128,
        market_commands: market,
    }
}

async fn engine(test_db: &TestDb, options: EngineOptions) -> TestEngine {
    TestEngine::with_options(test_db, false, options).await
}

fn place(
    account_id: Uuid,
    market_id: &str,
    price: u128,
    size: u128,
) -> (
    oneshot::Receiver<Result<OrderPlaced, ExchangeError>>,
    EngineRequest,
) {
    let (response_tx, response_rx) = oneshot::channel();
    let request = CommandBody::Place {
        market_id: market_id.to_string(),
        side: Side::Buy,
        order_type: OrderType::Limit,
        price: price.to_string(),
        size: size.to_string(),
    };
    let command = EngineRequest::Place(PlaceCommand {
        command_id: Uuid::new_v4(),
        account_id,
        order_id: Uuid::new_v4(),
        market_id: market_id.to_string(),
        side: Side::Buy,
        order_type: OrderType::Limit,
        price,
        size,
        request,
        ip: None,
        device_id: None,
        source: None,
        response_tx: Some(response_tx),
    });
    (response_rx, command)
}

async fn submit(tx: &mpsc::Sender<EngineRequest>, request: EngineRequest) {
    tx.send(request)
        .await
        .expect("engine ingress still accepts commands");
}

#[tokio::test]
async fn one_task_per_market() {
    let test_db = TestDb::setup().await.expect("db");
    let left = helpers::create_market_with_tokens(&test_db, "S2A", "USDC")
        .await
        .expect("market");
    let right = helpers::create_market_with_tokens(&test_db, "S2B", "USDT")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s2-task")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s2-task", "USDC", 1_000_000)
        .await
        .expect("credit");
    helpers::credit(&test_db.db, "s2-task", "USDT", 1_000_000)
        .await
        .expect("credit");
    let engine = engine(&test_db, EngineOptions::default()).await;
    let account = account_id_for("s2-task");
    let (left_rx, left_cmd) = place(account, &left.id, 1000, 1_000_000);
    let (right_rx, right_cmd) = place(account, &right.id, 1000, 1_000_000);
    submit(&engine.engine_tx, left_cmd).await;
    submit(&engine.engine_tx, right_cmd).await;
    left_rx.await.expect("left").expect("left order");
    right_rx.await.expect("right").expect("right order");
    let left_task = market_task_id(&left.id).expect("left task");
    let right_task = market_task_id(&right.id).expect("right task");
    assert_ne!(left_task, right_task);
}

#[tokio::test]
async fn account_queue_rejects_only_that_account() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "S2Q", "USDC")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s2-full")
        .await
        .expect("user");
    helpers::create_user(&test_db, "s2-other")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s2-full", "USDC", 1_000_000)
        .await
        .expect("credit");
    helpers::credit(&test_db.db, "s2-other", "USDC", 1_000_000)
        .await
        .expect("credit");
    let pause = Arc::new(tokio::sync::Mutex::new(()));
    let guard = pause.lock().await;
    let engine = engine(
        &test_db,
        EngineOptions {
            limits: limits(2, 100),
            pause: Some(Arc::clone(&pause)),
            ..EngineOptions::default()
        },
    )
    .await;
    let full = account_id_for("s2-full");
    let other = account_id_for("s2-other");
    let (first_rx, first) = place(full, &market.id, 1000, 1_000_000);
    let (second_rx, second) = place(full, &market.id, 1000, 1_000_000);
    let (third_rx, third) = place(full, &market.id, 1000, 1_000_000);
    let (other_rx, other_cmd) = place(other, &market.id, 1000, 1_000_000);
    submit(&engine.engine_tx, first).await;
    submit(&engine.engine_tx, second).await;
    submit(&engine.engine_tx, third).await;
    let rejected = third_rx.await.expect("third reply");
    assert!(
        matches!(rejected, Err(ExchangeError::AccountQueue)),
        "{rejected:?}"
    );
    submit(&engine.engine_tx, other_cmd).await;
    let mut other_rx = other_rx;
    tokio::select! {
        result = &mut other_rx => panic!("other account was refused or filled while paused: {result:?}"),
        _ = tokio::time::sleep(Duration::from_millis(200)) => {}
    }
    drop(guard);
    other_rx
        .await
        .expect("other reply")
        .expect("other account places");
    first_rx.await.expect("first reply").expect("first place");
    second_rx
        .await
        .expect("second reply")
        .expect("second place");
}

#[tokio::test]
async fn market_queue_full_refuses_the_next_command() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "S2F", "USDC")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s2-fullq")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s2-fullq", "USDC", 1_000_000)
        .await
        .expect("credit");
    let pause = Arc::new(tokio::sync::Mutex::new(()));
    let _guard = pause.lock().await;
    let engine = engine(
        &test_db,
        EngineOptions {
            limits: limits(32, 2),
            pause: Some(Arc::clone(&pause)),
            ..EngineOptions::default()
        },
    )
    .await;
    for _ in 0..2 {
        submit(
            &engine.engine_tx,
            EngineRequest::DropResting {
                market_id: market.id.clone(),
                order_ids: vec![Uuid::new_v4()],
            },
        )
        .await;
    }
    let (rx, command) = place(account_id_for("s2-fullq"), &market.id, 1000, 1_000_000);
    submit(&engine.engine_tx, command).await;
    let rejected = rx.await.expect("reply");
    assert!(
        matches!(rejected, Err(ExchangeError::QueueFull)),
        "{rejected:?}"
    );
}

#[tokio::test]
async fn cancel_stands_ahead_of_the_same_accounts_place() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "S2C", "USDC")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s2-cancel")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s2-cancel", "USDC", 15)
        .await
        .expect("credit");
    let engine = engine(&test_db, EngineOptions::default()).await;
    let account = account_id_for("s2-cancel");
    let (rest_rx, rest) = place(account, &market.id, 1000, 1_000_000);
    submit(&engine.engine_tx, rest).await;
    let resting = rest_rx.await.expect("rest reply").expect("resting buy");
    let resting_id = Uuid::parse_str(&resting.order.id).expect("order id");

    let (place_rx, later) = place(account, &market.id, 1000, 1_000_000);
    let (cancel_tx, cancel_rx) = oneshot::channel();
    engine
        .engine_tx
        .try_send(later)
        .expect("queue the later place");
    engine
        .engine_tx
        .try_send(EngineRequest::Cancel(CancelCommand {
            command_id: Uuid::new_v4(),
            account_id: account,
            order_id: resting_id,
            request: CommandBody::Cancel {
                order_id: resting_id.to_string(),
            },
            ip: None,
            device_id: None,
            response_tx: Some(cancel_tx),
        }))
        .expect("queue the cancel");
    let cancelled: OrderCancelled = cancel_rx
        .await
        .expect("cancel reply")
        .expect("cancel runs before the later place");
    assert_eq!(cancelled.order_id, resting_id.to_string());
    place_rx
        .await
        .expect("place reply")
        .expect("later place uses the unlocked balance");
}

#[tokio::test]
async fn two_markets_cannot_spend_the_same_quote_twice() {
    let test_db = TestDb::setup().await.expect("db");
    helpers::create_token(&test_db, "Q2S", 6, "Q2S")
        .await
        .expect("quote");
    helpers::create_token(&test_db, "B2A", 8, "B2A")
        .await
        .expect("base");
    helpers::create_token(&test_db, "B2B", 8, "B2B")
        .await
        .expect("base");
    let left = helpers::create_market(&test_db, "B2A", "Q2S")
        .await
        .expect("market");
    let right = helpers::create_market(&test_db, "B2B", "Q2S")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s2-spend")
        .await
        .expect("user");
    helpers::credit(&test_db.db, "s2-spend", "Q2S", 10)
        .await
        .expect("credit");
    let engine = engine(&test_db, EngineOptions::default()).await;
    let account = account_id_for("s2-spend");
    let (left_rx, left_cmd) = place(account, &left.id, 1000, 1_000_000);
    let (right_rx, right_cmd) = place(account, &right.id, 1000, 1_000_000);
    let tx = engine.engine_tx.clone();
    let (left_result, right_result) = tokio::join!(
        async {
            submit(&tx, left_cmd).await;
            left_rx.await.expect("left reply")
        },
        async {
            submit(&tx, right_cmd).await;
            right_rx.await.expect("right reply")
        }
    );
    let oks = [&left_result, &right_result]
        .iter()
        .filter(|result| result.is_ok())
        .count();
    assert_eq!(oks, 1, "left={left_result:?} right={right_result:?}");
    assert!(
        [&left_result, &right_result]
            .iter()
            .any(|result| { matches!(result, Err(ExchangeError::InsufficientBalance { .. })) }),
        "left={left_result:?} right={right_result:?}"
    );
    let balance = test_db
        .db
        .get_balance(account, "Q2S")
        .await
        .expect("balance");
    assert_eq!(balance.available + balance.locked, 10);
    assert_eq!(balance.locked, 10);
    assert_eq!(balance.available, 0);
}
