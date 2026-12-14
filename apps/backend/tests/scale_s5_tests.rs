//! Scale step 5: a house account keeps its own queue fund on the same door.

use std::sync::Arc;
use std::time::Duration;

use backend::db::account_id_for;
use backend::engine::queue::QueueLimits;
use backend::engine::EngineOptions;
use backend::errors::ExchangeError;
use backend::models::domain::{CommandBody, EngineRequest, OrderType, PlaceCommand, Side};
use exchange_test_utils::{helpers, TestDb, TestEngine};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

fn limits() -> QueueLimits {
    QueueLimits {
        customer_places: 2,
        house_places: 128,
        market_commands: 100,
    }
}

fn place(
    account_id: Uuid,
    market_id: &str,
) -> (
    oneshot::Receiver<Result<backend::models::api::OrderPlaced, ExchangeError>>,
    EngineRequest,
) {
    let (response_tx, response_rx) = oneshot::channel();
    let request = CommandBody::Place {
        market_id: market_id.to_string(),
        side: Side::Buy,
        order_type: OrderType::Limit,
        price: "1000".to_string(),
        size: "1000000".to_string(),
    };
    let command = EngineRequest::Place(PlaceCommand {
        command_id: Uuid::new_v4(),
        account_id,
        order_id: Uuid::new_v4(),
        market_id: market_id.to_string(),
        side: Side::Buy,
        order_type: OrderType::Limit,
        price: 1000,
        size: 1_000_000,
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

async fn insert_house(test_db: &TestDb, address: &str) -> Uuid {
    let id = account_id_for(address);
    sqlx::query(
        "INSERT INTO accounts (id, venue_id, signing_address, status, kind)
         VALUES ($1, $2, $3, 'approved', 'house')",
    )
    .bind(id)
    .bind(backend::venue::id())
    .bind(address)
    .execute(&test_db.db.postgres)
    .await
    .expect("house account");
    id
}

/// House places past the customer cap stay on the same market queue.
/// That does not reject another account and does not shed the market.
#[tokio::test]
async fn house_queue_does_not_use_customer_slots() {
    let test_db = TestDb::setup().await.expect("db");
    let market = helpers::create_market_with_tokens(&test_db, "S5H", "USDC")
        .await
        .expect("market");
    helpers::create_user(&test_db, "s5-cust")
        .await
        .expect("customer");
    helpers::create_user(&test_db, "s5-other")
        .await
        .expect("other");
    let house = insert_house(&test_db, "s5-house").await;
    let pause = Arc::new(tokio::sync::Mutex::new(()));
    let guard = pause.lock().await;
    let engine = TestEngine::with_options(
        &test_db,
        false,
        EngineOptions {
            limits: limits(),
            pause: Some(Arc::clone(&pause)),
            ..EngineOptions::default()
        },
    )
    .await;
    let customer = account_id_for("s5-cust");
    let other = account_id_for("s5-other");

    let (_house_a, house_a) = place(house, &market.id);
    let (_house_b, house_b) = place(house, &market.id);
    let (house_c_rx, house_c) = place(house, &market.id);
    submit(&engine.engine_tx, house_a).await;
    submit(&engine.engine_tx, house_b).await;
    submit(&engine.engine_tx, house_c).await;
    let (cust_rx, cust) = place(customer, &market.id);
    let (_second_rx, second) = place(customer, &market.id);
    let (third_rx, third) = place(customer, &market.id);
    let (other_rx, other_cmd) = place(other, &market.id);
    submit(&engine.engine_tx, cust).await;
    submit(&engine.engine_tx, second).await;
    submit(&engine.engine_tx, third).await;
    submit(&engine.engine_tx, other_cmd).await;

    let rejected = third_rx.await.expect("customer reply");
    assert!(
        matches!(rejected, Err(ExchangeError::AccountQueue)),
        "{rejected:?}"
    );
    let mut house_c_rx = house_c_rx;
    let mut cust_rx = cust_rx;
    let mut other_rx = other_rx;
    tokio::select! {
        result = &mut house_c_rx => panic!("house fund was treated as the customer cap: {result:?}"),
        result = &mut cust_rx => panic!("customer under the cap was refused while paused: {result:?}"),
        result = &mut other_rx => panic!("other account was refused while paused: {result:?}"),
        _ = tokio::time::sleep(Duration::from_millis(200)) => {}
    }
    drop(guard);
    drop(house_c_rx);
    drop(cust_rx);
    drop(other_rx);
}
