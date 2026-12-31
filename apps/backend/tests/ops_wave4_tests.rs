//! Spec 13 wave 4: /risk reads, insert-only thresholds, role gates.
//! `cargo test -p backend --features test-tools --test ops_wave4_tests`

use std::fs;
use std::path::PathBuf;
use std::sync::Once;

use backend::auth;
use backend::db::Db;
use backend::models::domain::{InvestorScope, MarketStatus};
use backend::ops;
use backend::venue;
use chrono::{Duration, Utc};
use exchange_test_utils::{helpers, TestServer};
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
            std::env::temp_dir().join("exchange-kyc-ops-wave4"),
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
    _staff_c: Uuid,
    address_a: String,
    address_b: String,
    address_c: String,
    secret_a: Vec<u8>,
    secret_b: Vec<u8>,
    secret_c: Vec<u8>,
    market_id: String,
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
        _staff_c: staff_c,
        address_a,
        address_b,
        address_c,
        secret_a,
        secret_b,
        secret_c,
        market_id: market.id,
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
        "reason": "ops wave 4"
    })
}

fn admin_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../frontend_admin/src")
}

fn read_admin(rel: &str) -> String {
    fs::read_to_string(admin_src().join(rel)).unwrap_or_else(|_| panic!("missing {rel}"))
}

#[tokio::test]
async fn ops_1_support_cannot_write_or_see_surveillance() {
    let world = world().await;
    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, body) = get(&world, &support, "/ops/parameters").await;
    assert_eq!(status, 200, "{body}");
    assert!(body.get("surveillance").is_none(), "{body}");
    assert!(body.get("complaints").is_some(), "{body}");

    let (status, body) = post(
        &world,
        &support,
        "/ops/parameters/surveillance",
        surveillance_body(world.staff, 9),
    )
    .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], "ROLE_FORBIDDEN");

    let page = read_admin("app/risk/page.tsx");
    assert!(page.contains("\"surveillance\" in current"));
    assert!(page.contains("canCompliance"));
    assert!(!page.contains("/api/admin"));
}

#[tokio::test]
async fn ops_2_cancel_min_count_inserts_a_new_row() {
    let world = world().await;
    let compliance = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = two(
        &world,
        "/ops/parameters/surveillance",
        surveillance_body(world.staff_b, 13),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (status, current) = get(&world, &compliance, "/ops/parameters").await;
    assert_eq!(status, 200, "{current}");
    assert_eq!(current["surveillance"]["cancel_min_count"], 13);

    let (status, history) = get(&world, &compliance, "/ops/parameters/history").await;
    assert_eq!(status, 200, "{history}");
    let rows = history["surveillance"].as_array().expect("history");
    assert!(rows.len() >= 2, "{history}");
    assert_eq!(rows[0]["cancel_min_count"], 13);
    assert_ne!(rows[1]["cancel_min_count"], 13);

    let page = read_admin("app/risk/page.tsx");
    assert!(page.contains("/ops/parameters/history"));
    assert!(page.contains("Chèn dòng mới") || page.contains("risk.insert"));
    let redirect = read_admin("app/parameters/page.tsx");
    assert!(redirect.contains("redirect(\"/risk\")"));
}

#[tokio::test]
async fn ops_16_two_market_insert_caps_and_engine_rejects() {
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
            "max_order_quote": "10",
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
    assert_eq!(current["risk_caps"]["max_order_quote"], "10");

    let customer = helpers::open_session(&world.db, "0xops-wave4")
        .await
        .unwrap();
    sqlx::query(
        "UPDATE accounts SET status = 'approved', investor_class = 'domestic' WHERE id = $1",
    )
    .bind(customer.account_id)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    world
        .db
        .credit_opening(customer.account_id, "VND", 1_000)
        .await
        .unwrap();
    let response = client()
        .post(world.server.url("/api/trade"))
        .bearer_auth(&customer.token)
        .json(&json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": world.market_id,
            "side": "buy",
            "order_type": "limit",
            "price": "20",
            "size": "1",
        }))
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap_or(json!({}));
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["code"], "RISK_LIMIT");

    let ops = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/api/rest/ops_crud.rs"),
    )
    .unwrap();
    assert!(!ops.contains("UPDATE venue_risk_caps"));
    let desk =
        fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/api/rest/desk.rs"))
            .unwrap();
    assert!(!desk.contains("UPDATE venue_risk_caps"));
}
