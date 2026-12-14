//! Scale step 4: history leaves the write role, archive stays in this database,
//! one primary lookup per session hash, ingest failure does not delete a trade.

use std::sync::Arc;

use backend::auth::ApiKeyLimiter;
use backend::db::Client;
use backend::ingest;
use backend::models::domain::OrderStatus;
use chrono::{Duration, Utc};
use exchange_test_utils::{helpers, TestDb};
use sqlx::PgPool;
use uuid::Uuid;

#[tokio::test]
async fn degraded_limiter_caps_and_command_id_is_not_a_new_hit() {
    let limiter = ApiKeyLimiter::degraded(2);
    assert!(limiter.admit("key-1", 2, 100, None).await.is_none());
    assert!(limiter.admit("key-1", 2, 100, None).await.is_none());
    assert!(limiter.admit("key-1", 2, 100, None).await.is_some());

    let limiter = ApiKeyLimiter::new();
    assert!(limiter
        .admit("key-2", 2, 1, Some("cmd-1"))
        .await
        .is_none());
    assert!(limiter
        .admit("key-2", 2, 1, Some("cmd-1"))
        .await
        .is_none());
    assert!(limiter
        .admit("key-2", 2, 1, Some("cmd-2"))
        .await
        .is_some());
}

#[tokio::test]
async fn read_plane_archive_session_and_ingest() {
    let mut test_db = TestDb::setup().await.expect("db");
    let pool = test_db.db.postgres.clone();
    let databases_before: i64 = sqlx::query_scalar("SELECT count(*)::bigint FROM pg_database")
        .fetch_one(&pool)
        .await
        .expect("databases");

    let edge: String = sqlx::query_scalar(
        "SELECT coalesce(array_to_string(rolconfig, ','), '') FROM pg_roles WHERE rolname = 'edge'",
    )
    .fetch_one(&pool)
    .await
    .expect("edge role");
    let sequencer: String = sqlx::query_scalar(
        "SELECT coalesce(array_to_string(rolconfig, ','), '') FROM pg_roles WHERE rolname = 'sequencer'",
    )
    .fetch_one(&pool)
    .await
    .expect("sequencer role");
    assert!(
        edge.contains("statement_timeout=2s"),
        "edge timeout: {edge}"
    );
    assert!(
        sequencer.contains("statement_timeout=5s"),
        "sequencer timeout: {sequencer}"
    );

    sqlx::query("ALTER ROLE report WITH LOGIN PASSWORD 'report-test'")
        .execute(&pool)
        .await
        .expect("report login");
    let host = test_db
        .postgres_url
        .split('@')
        .nth(1)
        .expect("postgres host");
    let report = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&format!("postgres://report:report-test@{host}"))
        .await;
    let message = report.expect_err("report cannot connect").to_string();
    assert!(
        message.to_lowercase().contains("permission denied"),
        "report connect error: {message}"
    );

    let history = test_db.db.history_role().await.expect("history role");
    assert_eq!(history, "replica_reader");
    let writer: String = sqlx::query_scalar("SELECT current_user")
        .fetch_one(&pool)
        .await
        .expect("writer");
    assert_ne!(writer, "replica_reader");
    let write = sqlx::query("INSERT INTO tokens (ticker, decimals, name) VALUES ('S4NO', 0, 'no')")
        .execute(&test_db.db.replica)
        .await;
    assert!(write.is_err(), "history pool accepts a write");

    let buyer = helpers::create_user(&test_db, "0xs4buyer")
        .await
        .expect("buyer");
    let seller = helpers::create_user(&test_db, "0xs4seller")
        .await
        .expect("seller");
    let market = helpers::create_market_with_tokens(&test_db, "S4BASE", "S4QUOTE")
        .await
        .expect("market");

    let fresh_buyer = Uuid::new_v4();
    let fresh_seller = Uuid::new_v4();
    let fresh_trade = Uuid::new_v4();
    let fresh_at = Utc::now() - Duration::minutes(1);
    insert_order(
        &pool,
        fresh_buyer,
        buyer.id,
        &market.id,
        "filled",
        fresh_at,
    )
    .await;
    insert_order(
        &pool,
        fresh_seller,
        seller.id,
        &market.id,
        "filled",
        fresh_at,
    )
    .await;
    insert_trade(
        &pool,
        fresh_trade,
        &market.id,
        buyer.id,
        seller.id,
        fresh_buyer,
        fresh_seller,
        fresh_at,
    )
    .await;

    let copied = ingest::pull_once(&test_db.db).await.expect("ingest");
    assert_eq!(copied, 1);
    assert_eq!(ingest::pull_once(&test_db.db).await.expect("idle"), 0);
    let cursor: Uuid = sqlx::query_scalar("SELECT last_id FROM ingest_cursor WHERE venue_id = $1")
        .bind(backend::venue::id())
        .fetch_one(&pool)
        .await
        .expect("cursor");
    assert_eq!(cursor, fresh_trade);

    let later = Uuid::new_v4();
    let later_buyer = Uuid::new_v4();
    let later_seller = Uuid::new_v4();
    let later_at = Utc::now();
    insert_order(&pool, later_buyer, buyer.id, &market.id, "filled", later_at).await;
    insert_order(
        &pool,
        later_seller,
        seller.id,
        &market.id,
        "filled",
        later_at,
    )
    .await;
    insert_trade(
        &pool,
        later,
        &market.id,
        buyer.id,
        seller.id,
        later_buyer,
        later_seller,
        later_at,
    )
    .await;
    let saved = test_db.db.clickhouse.clone();
    test_db.db.clickhouse = Client::default().with_url("http://127.0.0.1:1");
    let failed = ingest::pull_once(&test_db.db).await;
    test_db.db.clickhouse = saved;
    assert!(failed.is_err(), "broken clickhouse still copied");
    assert_eq!(
        count_id(&pool, "SELECT count(*)::bigint FROM trades WHERE id = $1", later).await,
        1,
        "failed ingest deleted the trade"
    );
    let cursor_after: Uuid =
        sqlx::query_scalar("SELECT last_id FROM ingest_cursor WHERE venue_id = $1")
            .bind(backend::venue::id())
            .fetch_one(&pool)
            .await
            .expect("cursor after failure");
    assert_eq!(cursor_after, fresh_trade);

    let cold = Utc::now() - Duration::days(100);
    let ancient = Utc::now() - Duration::days(4015);
    let cold_buyer = Uuid::new_v4();
    let cold_seller = Uuid::new_v4();
    let cold_trade = Uuid::new_v4();
    let open_order = Uuid::new_v4();
    let ancient_order = Uuid::new_v4();
    insert_order(&pool, cold_buyer, buyer.id, &market.id, "filled", cold).await;
    insert_order(&pool, cold_seller, seller.id, &market.id, "filled", cold).await;
    insert_trade(
        &pool,
        cold_trade,
        &market.id,
        buyer.id,
        seller.id,
        cold_buyer,
        cold_seller,
        cold,
    )
    .await;
    insert_order(&pool, open_order, buyer.id, &market.id, "pending", cold).await;
    insert_order(
        &pool,
        ancient_order,
        buyer.id,
        &market.id,
        "filled",
        ancient,
    )
    .await;

    sqlx::query("SELECT archive.detach_cold(NOW())")
        .execute(&pool)
        .await
        .expect("detach");
    assert_eq!(
        count_id(
            &pool,
            "SELECT count(*)::bigint FROM orders WHERE id = $1",
            cold_buyer
        )
        .await,
        0
    );
    assert_eq!(
        count_id(
            &pool,
            "SELECT count(*)::bigint FROM archive.orders WHERE id = $1",
            cold_buyer
        )
        .await,
        1
    );
    assert_eq!(
        count_id(
            &pool,
            "SELECT count(*)::bigint FROM trades WHERE id = $1",
            cold_trade
        )
        .await,
        0
    );
    assert_eq!(
        count_id(
            &pool,
            "SELECT count(*)::bigint FROM archive.trades WHERE id = $1",
            cold_trade
        )
        .await,
        1
    );
    assert_eq!(
        count_id(
            &pool,
            "SELECT count(*)::bigint FROM orders WHERE id = $1",
            open_order
        )
        .await,
        1
    );
    let trades = test_db
        .db
        .list_trades_for_account(buyer.id, None, 20)
        .await
        .expect("history");
    assert!(trades.iter().any(|trade| trade.id == cold_trade));
    assert!(trades.iter().any(|trade| trade.id == fresh_trade));
    let open = test_db
        .db
        .list_orders_for_account(buyer.id, None, Some(OrderStatus::Pending), 20)
        .await
        .expect("open orders");
    assert!(open.iter().any(|order| order.id == open_order));

    sqlx::query("SELECT archive.drop_expired(NOW())")
        .execute(&pool)
        .await
        .expect("drop");
    assert_eq!(
        count_id(
            &pool,
            "SELECT count(*)::bigint FROM archive.orders WHERE id = $1",
            ancient_order
        )
        .await,
        0
    );
    assert_eq!(
        count_id(
            &pool,
            "SELECT count(*)::bigint FROM archive.orders WHERE id = $1",
            cold_buyer
        )
        .await,
        1
    );
    let (database, region): (String, String) = sqlx::query_as(
        "SELECT database_name, region FROM archive.placement WHERE id = 1",
    )
    .fetch_one(&pool)
    .await
    .expect("placement");
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .expect("database");
    assert_eq!(database, current);
    assert_eq!(region, "vn");
    let databases_after: i64 = sqlx::query_scalar("SELECT count(*)::bigint FROM pg_database")
        .fetch_one(&pool)
        .await
        .expect("databases after");
    assert_eq!(databases_before, databases_after);

    let hash = [4u8; 32];
    test_db
        .db
        .create_session(
            buyer.id,
            &hash,
            Utc::now() + Duration::hours(1),
            None,
            Some("s4"),
        )
        .await
        .expect("session");
    let start = Arc::new(tokio::sync::Barrier::new(16));
    let mut joins = Vec::new();
    for _ in 0..16 {
        let db = test_db.db.clone();
        let start = start.clone();
        joins.push(tokio::spawn(async move {
            start.wait().await;
            db.account_for_session_token(&hash).await.expect("lookup")
        }));
    }
    for join in joins {
        let found = join.await.expect("task").expect("account");
        assert_eq!(found.id, buyer.id);
    }
    assert_eq!(test_db.db.session_primary_reads(), 1);
    let again = test_db
        .db
        .account_for_session_token(&hash)
        .await
        .expect("cached");
    assert_eq!(again.expect("hit").id, buyer.id);
    assert_eq!(test_db.db.session_primary_reads(), 1);
    test_db.db.revoke_session(&hash).await.expect("revoke");
    let gone = test_db
        .db
        .account_for_session_token(&hash)
        .await
        .expect("revoked");
    assert!(gone.is_none());
    assert_eq!(test_db.db.session_primary_reads(), 1);
}

async fn count_id(pool: &PgPool, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("count")
}

async fn insert_order(
    pool: &PgPool,
    id: Uuid,
    account_id: Uuid,
    market_id: &str,
    status: &str,
    at: chrono::DateTime<Utc>,
) {
    let filled = if status == "pending" { "0" } else { "1000" };
    sqlx::query(
        r#"
        INSERT INTO orders (
            id, account_id, command_id, market_id, price, size, side, type, status,
            filled_size, created_at, updated_at
        )
        VALUES (
            $1, $2, $3, $4, 1000, 1000, 'buy', 'limit', $5::order_status,
            $6::numeric, $7, $7
        )
        "#,
    )
    .bind(id)
    .bind(account_id)
    .bind(Uuid::new_v4())
    .bind(market_id)
    .bind(status)
    .bind(filled)
    .bind(at)
    .execute(pool)
    .await
    .expect("insert order");
}

async fn insert_trade(
    pool: &PgPool,
    id: Uuid,
    market_id: &str,
    buyer: Uuid,
    seller: Uuid,
    buyer_order: Uuid,
    seller_order: Uuid,
    at: chrono::DateTime<Utc>,
) {
    sqlx::query(
        r#"
        INSERT INTO trades (
            id, market_id, buyer_account_id, seller_account_id, buyer_order_id, seller_order_id,
            price, size, side, timestamp, quote_amount, buyer_fee, seller_fee,
            maker_fee_bps_applied, taker_fee_bps_applied
        )
        VALUES (
            $1, $2, $3, $4, $5, $6,
            1000, 1000, 'buy', $7, 1000, 0, 0,
            0, 0
        )
        "#,
    )
    .bind(id)
    .bind(market_id)
    .bind(buyer)
    .bind(seller)
    .bind(buyer_order)
    .bind(seller_order)
    .bind(at)
    .execute(pool)
    .await
    .expect("insert trade");
}
