//! Spec 13 wave 1: ops routes, roles, two-person doors, parameter history.
//! `cargo test -p backend --features test-tools --test ops_wave1_tests`

use std::sync::Once;

use backend::auth;
use backend::db::Db;
use backend::models::domain::{InvestorScope, MarketStatus};
use backend::ops;
use backend::venue;
use chrono::{Duration, Utc};
use exchange_test_utils::TestServer;
use serde_json::{json, Value};
use uuid::Uuid;

static VN_ENV: Once = Once::new();

fn ensure_vn_env() {
    VN_ENV.call_once(|| {
        let _ = env_logger::try_init();
        std::env::set_var("VENUE_ID", venue::VN);
        std::env::set_var("PII_KEY", "11".repeat(32));
        std::env::set_var("PII_HMAC_KEY", "22".repeat(32));
        std::env::set_var(
            "KYC_STORE",
            std::env::temp_dir().join("exchange-kyc-ops-wave1"),
        );
        std::env::remove_var("TRUST_PROXY");
    });
    assert_eq!(venue::id(), venue::VN);
}

struct World {
    server: TestServer,
    db: Db,
    staff: Uuid,
    staff_b: Uuid,
    staff_c: Uuid,
    address_a: String,
    address_b: String,
    address_c: String,
    secret_a: Vec<u8>,
    secret_b: Vec<u8>,
    secret_c: Vec<u8>,
}

async fn world() -> World {
    ensure_vn_env();
    let server = TestServer::start().await.expect("server");
    let db = server.db().clone();
    db.create_token("VND".into(), 0, "Dong".into())
        .await
        .expect("vnd");
    db.create_token("BASE".into(), 0, "Base".into())
        .await
        .expect("base");
    let secret_a =
        hex::decode("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
    let secret_b =
        hex::decode("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789").unwrap();
    let secret_c =
        hex::decode("1111111111111111111111111111111111111111111111111111111111111111").unwrap();
    let (address_a, _) = auth::sign_personal(&secret_a, "a").unwrap();
    let (address_b, _) = auth::sign_personal(&secret_b, "b").unwrap();
    let (address_c, _) = auth::sign_personal(&secret_c, "c").unwrap();
    let staff = db
        .insert_staff_member(venue::VN, "An", None)
        .await
        .expect("staff");
    let staff_b = db
        .insert_staff_member(venue::VN, "Binh", None)
        .await
        .expect("staff b");
    let staff_c = db
        .insert_staff_member(venue::VN, "Chi", None)
        .await
        .expect("staff c");
    for (id, address) in [
        (staff, address_a.as_str()),
        (staff_b, address_b.as_str()),
        (staff_c, address_c.as_str()),
    ] {
        sqlx::query("UPDATE staff_members SET signing_address = $1 WHERE id = $2")
            .bind(address)
            .bind(id)
            .execute(&db.postgres)
            .await
            .unwrap();
    }
    for role in [
        "kyc",
        "withdrawals",
        "market",
        "reconciliation",
        "compliance",
        "legal",
        "support",
        "engineering",
    ] {
        grant(&db, staff, staff_b, role).await;
        grant(&db, staff_b, staff, role).await;
    }
    grant(&db, staff_c, staff, "support").await;
    let opened = Utc::now() - Duration::days(40);
    sqlx::query(
        "INSERT INTO fee_schedules (venue_id, maker_fee_bps, taker_fee_bps, vat_bps, announced_at, effective_at, opening, created_by)
         VALUES ('vn', 10, 10, 0, $1, $1, TRUE, $2)",
    )
    .bind(opened)
    .bind(staff)
    .execute(&db.postgres)
    .await
    .unwrap();
    let market = db
        .create_market(
            "BASE".into(),
            "VND".into(),
            1,
            1,
            1,
            50,
            50,
            500,
            Some(InvestorScope::AnyVerified),
        )
        .await
        .unwrap();
    db.insert_listing_notice(&market.id, &format!("CV-{}", market.id))
        .await
        .unwrap();
    db.set_market_status(&market.id, MarketStatus::Trading)
        .await
        .unwrap();
    World {
        server,
        db,
        staff,
        staff_b,
        staff_c,
        address_a,
        address_b,
        address_c,
        secret_a,
        secret_b,
        secret_c,
    }
}

async fn grant(db: &Db, staff: Uuid, other: Uuid, role: &str) {
    sqlx::query(
        "INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b) VALUES ($1, $2::staff_role, 'grant', $3, $4)",
    )
    .bind(staff)
    .bind(role)
    .bind(other)
    .bind(staff)
    .execute(&db.postgres)
    .await
    .unwrap();
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

async fn login(world: &World, address: &str, secret: &[u8]) -> String {
    let issued = Utc::now().timestamp_millis();
    let nonce = Uuid::new_v4().simple().to_string();
    let message = ops::ops_message(address, &nonce, issued);
    let (_, signature) = auth::sign_personal(secret, &message).unwrap();
    let response = client()
        .post(format!("{}/ops/session", world.server.ops_url))
        .json(&json!({
            "signing_address": address,
            "nonce": nonce,
            "issued_at": issued,
            "signature": signature,
        }))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body: Value = response.json().await.unwrap();
    assert_eq!(status, 200, "{body}");
    body["token"].as_str().unwrap().to_string()
}

async fn get(world: &World, token: &str, path: &str) -> (u16, Value) {
    let response = client()
        .get(format!("{}{path}", world.server.ops_url))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body = response.json().await.unwrap_or(json!({}));
    (status, body)
}

async fn post(world: &World, token: &str, path: &str, body: Value) -> (u16, Value) {
    let response = client()
        .post(format!("{}{path}", world.server.ops_url))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body = response.json().await.unwrap_or(json!({}));
    (status, body)
}

async fn two(world: &World, path: &str, body: Value) -> (u16, Value) {
    let first = login(world, &world.address_a, &world.secret_a).await;
    let (status, reply) = post(world, &first, path, body.clone()).await;
    assert_eq!(status, 409, "{reply}");
    assert_eq!(reply["code"], "APPROVAL_NEEDS_SECOND", "{reply}");
    let second = login(world, &world.address_b, &world.secret_b).await;
    post(world, &second, path, body).await
}

fn surveillance_body(actor_b: Uuid, cancel_min_count: i32) -> Value {
    json!({
        "enabled": true,
        "wash_window_seconds": 300,
        "cancel_window_seconds": 120,
        "cancel_min_count": cancel_min_count,
        "cancel_ratio_bps": 8000,
        "cancel_move_bps": 50,
        "push_window_seconds": 300,
        "push_min_prints": 5,
        "push_max_print_quote": "1000000",
        "push_band_bps": 100,
        "risky_window_seconds": 3600,
        "shared_window_seconds": 86400,
        "shared_min_accounts": 3,
        "pass_window_seconds": 86400,
        "pass_near_bps": 8000,
        "scan_interval_seconds": 60,
        "house_share_bps": 10000,
        "house_window_seconds": 3600,
        "actor_b": actor_b,
        "reason": "ops wave 1"
    })
}

#[tokio::test]
async fn missing_role_is_403_and_self_approval_is_rejected() {
    let world = world().await;
    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, body) = post(
        &world,
        &support,
        "/ops/parameters/surveillance",
        surveillance_body(world.staff, 9),
    )
    .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], "ROLE_FORBIDDEN");

    let market = login(&world, &world.address_a, &world.secret_a).await;
    let body = json!({
        "max_order_quote": "100000000",
        "max_open_orders": 50,
        "max_orders_per_minute": 30,
        "max_daily_loss_quote": "10000000",
        "price_band_bps": 500,
        "api_read_per_10s": 200,
        "api_trade_per_10s": 100,
        "reason": "same person"
    });
    let (status, reply) = post(&world, &market, "/ops/parameters/risk-caps", body.clone()).await;
    assert_eq!(status, 409, "{reply}");
    assert_eq!(reply["code"], "APPROVAL_NEEDS_SECOND");
    let (status, reply) = post(&world, &market, "/ops/parameters/risk-caps", body).await;
    assert_eq!(status, 403, "{reply}");
    assert_eq!(reply["code"], "SELF_APPROVAL");
}

#[tokio::test]
async fn parameter_history_is_readable_after_insert() {
    let world = world().await;
    let compliance = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = two(
        &world,
        "/ops/parameters/surveillance",
        surveillance_body(world.staff_b, 11),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (status, history) = get(&world, &compliance, "/ops/parameters/history").await;
    assert_eq!(status, 200, "{history}");
    let rows = history["surveillance"].as_array().expect("history");
    assert!(rows.len() >= 2, "{history}");
    assert_eq!(rows[0]["cancel_min_count"], 11);

    let (status, current) = get(&world, &compliance, "/ops/parameters").await;
    assert_eq!(status, 200, "{current}");
    assert_eq!(current["surveillance"]["cancel_min_count"], 11);

    let old: i32 = sqlx::query_scalar(
        "SELECT cancel_min_count FROM surveillance_parameters WHERE venue_id = 'vn' ORDER BY effective_at ASC LIMIT 1",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert_ne!(old, 11);
}

#[tokio::test]
async fn legal_inserts_usdvnd_rate_and_support_cannot_read_it() {
    let world = world().await;
    let legal = login(&world, &world.address_a, &world.secret_a).await;
    let (status, current) = get(&world, &legal, "/ops/parameters").await;
    assert_eq!(status, 200, "{current}");
    assert!(current.get("fx_rate").is_some(), "{current}");
    assert!(current["fx_rate"].is_null(), "{current}");

    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, hidden) = get(&world, &support, "/ops/parameters").await;
    assert_eq!(status, 200, "{hidden}");
    assert!(hidden.get("fx_rate").is_none(), "{hidden}");
    let (status, denied) = post(
        &world,
        &support,
        "/ops/parameters/fx-rate",
        json!({
            "vnd_per_usd_numerator": "25000",
            "vnd_per_usd_denominator": "1",
            "reason": "support cannot write fx"
        }),
    )
    .await;
    assert_eq!(status, 403, "{denied}");
    assert_eq!(denied["code"], "ROLE_FORBIDDEN");

    let (status, body) = two(
        &world,
        "/ops/parameters/fx-rate",
        json!({
            "vnd_per_usd_numerator": "25000",
            "vnd_per_usd_denominator": "1",
            "reason": "legal locks usdvnd"
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (status, current) = get(&world, &legal, "/ops/parameters").await;
    assert_eq!(status, 200, "{current}");
    assert_eq!(current["fx_rate"]["vnd_per_usd_numerator"], "25000");
    assert_eq!(current["fx_rate"]["vnd_per_usd_denominator"], "1");

    let compliance = login(&world, &world.address_b, &world.secret_b).await;
    let (status, seen) = get(&world, &compliance, "/ops/parameters").await;
    assert_eq!(status, 200, "{seen}");
    assert_eq!(seen["fx_rate"]["vnd_per_usd_numerator"], "25000");

    let (status, history) = get(&world, &legal, "/ops/parameters/history").await;
    assert_eq!(status, 200, "{history}");
    let rows = history["fx_rate"].as_array().expect("fx history");
    assert_eq!(rows.len(), 1, "{history}");
    assert_eq!(rows[0]["vnd_per_usd_numerator"], "25000");

    let (status, bad) = post(
        &world,
        &legal,
        "/ops/parameters/fx-rate",
        json!({
            "vnd_per_usd_numerator": "0",
            "vnd_per_usd_denominator": "1",
            "reason": "zero is not a rate"
        }),
    )
    .await;
    assert_eq!(status, 400, "{bad}");
}

#[tokio::test]
async fn legal_inserts_price_mark_and_support_cannot_read_it() {
    let world = world().await;
    let legal = login(&world, &world.address_a, &world.secret_a).await;
    let (status, current) = get(&world, &legal, "/ops/parameters").await;
    assert_eq!(status, 200, "{current}");
    assert!(current.get("price_marks").is_some(), "{current}");
    assert_eq!(current["price_marks"].as_array().map(Vec::len), Some(0));

    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, hidden) = get(&world, &support, "/ops/parameters").await;
    assert_eq!(status, 200, "{hidden}");
    assert!(hidden.get("price_marks").is_none(), "{hidden}");
    let (status, denied) = post(
        &world,
        &support,
        "/ops/parameters/price-mark",
        json!({
            "token": "BASE",
            "vnd_numerator": "1000",
            "vnd_denominator": "1",
            "reason": "support cannot write marks"
        }),
    )
    .await;
    assert_eq!(status, 403, "{denied}");
    assert_eq!(denied["code"], "ROLE_FORBIDDEN");

    let (status, body) = two(
        &world,
        "/ops/parameters/price-mark",
        json!({
            "token": "BASE",
            "vnd_numerator": "1000",
            "vnd_denominator": "1",
            "reason": "legal locks token mark"
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (status, current) = get(&world, &legal, "/ops/parameters").await;
    assert_eq!(status, 200, "{current}");
    let marks = current["price_marks"].as_array().expect("marks");
    assert_eq!(marks.len(), 1, "{current}");
    assert_eq!(marks[0]["token"], "BASE");
    assert_eq!(marks[0]["vnd_numerator"], "1000");
    assert_eq!(marks[0]["vnd_denominator"], "1");

    let (status, history) = get(&world, &legal, "/ops/parameters/history").await;
    assert_eq!(status, 200, "{history}");
    let rows = history["price_marks"].as_array().expect("mark history");
    assert_eq!(rows.len(), 1, "{history}");
    assert_eq!(rows[0]["vnd_numerator"], "1000");
}

#[tokio::test]
async fn support_cannot_read_surveillance_history() {
    let world = world().await;
    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, body) = get(&world, &support, "/ops/parameters/history").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.get("surveillance").is_none(), "{body}");
    assert!(body.get("complaints").is_some(), "{body}");
}

#[tokio::test]
async fn venue_risk_caps_insert_keeps_old_row() {
    let world = world().await;
    let market = login(&world, &world.address_a, &world.secret_a).await;
    let before: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM venue_risk_caps WHERE venue_id = 'vn'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    let (status, body) = two(
        &world,
        "/ops/parameters/risk-caps",
        json!({
            "max_order_quote": "90000000",
            "max_open_orders": 40,
            "max_orders_per_minute": 20,
            "max_daily_loss_quote": "9000000",
            "price_band_bps": 400,
            "api_read_per_10s": 150,
            "api_trade_per_10s": 80,
            "reason": "tighten caps"
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let after: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM venue_risk_caps WHERE venue_id = 'vn'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert_eq!(after, before + 1);
    let (status, current) = get(&world, &market, "/ops/parameters").await;
    assert_eq!(status, 200, "{current}");
    assert_eq!(current["risk_caps"]["max_open_orders"], 40);
}

#[tokio::test]
async fn engineering_cannot_open_account_page() {
    let world = world().await;
    sqlx::query(
        "INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b) VALUES ($1, 'engineering', 'grant', $2, $1)",
    )
    .bind(world.staff_c)
    .bind(world.staff)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b) VALUES ($1, 'support', 'revoke', $2, $3)",
    )
    .bind(world.staff_c)
    .bind(world.staff)
    .bind(world.staff_b)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let engineering = login(&world, &world.address_c, &world.secret_c).await;
    let account = world
        .db
        .get_or_create_account("0xops-wave1")
        .await
        .unwrap()
        .0
        .id;
    let (status, body) = get(&world, &engineering, &format!("/ops/accounts/{account}")).await;
    assert_eq!(status, 403, "{body}");
}

#[tokio::test]
async fn compliance_records_address_screening_on_ops() {
    let world = world().await;
    world
        .db
        .create_token("ETH".into(), 18, "Ether".into())
        .await
        .expect("eth");
    let token = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = post(
        &world,
        &token,
        "/ops/addresses/screen",
        json!({
            "token": "ETH",
            "address": "0x70997970C51812dc3A010C7d01b50e0d17dc79C8",
            "outcome": "clear",
            "list_name": "sanctions",
            "list_version": "2026-12"
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["outcome"], "clear");
    let (status, listed) = get(
        &world,
        &token,
        "/ops/addresses/screen?token=ETH&address=0x70997970C51812dc3A010C7d01b50e0d17dc79C8",
    )
    .await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["screenings"][0]["outcome"], "clear");
    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, denied) = post(
        &world,
        &support,
        "/ops/addresses/screen",
        json!({
            "token": "ETH",
            "address": "0x70997970C51812dc3A010C7d01b50e0d17dc79C8",
            "outcome": "clear"
        }),
    )
    .await;
    assert_eq!(status, 403, "{denied}");
}
