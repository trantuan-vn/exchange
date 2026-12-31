//! Spec 13 wave 5: today strip, account page roles, account risk limits.
//! `cargo test -p backend --features test-tools --test ops_wave5_tests`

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
            std::env::temp_dir().join("exchange-kyc-ops-wave5"),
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

fn code(body: &Value) -> &str {
    body["code"].as_str().unwrap_or("")
}

#[tokio::test]
async fn compliance_sees_alerts_open_over_four_hours() {
    let world = world().await;
    let account = world
        .db
        .get_or_create_account("0xops-wave5-alert")
        .await
        .unwrap()
        .0
        .id;
    sqlx::query(
        "INSERT INTO surveillance_alerts (venue_id, rule, subject_key, window_start, detail, created_at)
         VALUES ('vn', 'wash', $1, NOW() - INTERVAL '5 hours', $2, NOW() - INTERVAL '5 hours')",
    )
    .bind(account.as_bytes().as_slice())
    .bind(json!({ "account_id": account.to_string() }))
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let token = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = get(&world, &token, "/ops/risk/today").await;
    assert_eq!(status, 200, "{body}");
    assert!(
        body["alerts_open_over_4h"].as_i64().unwrap_or(0) >= 1,
        "{body}"
    );
    let (status, today) = get(&world, &token, "/ops/today").await;
    assert_eq!(status, 200, "{today}");
    assert!(today.get("alerts").is_some(), "{today}");
}

#[tokio::test]
async fn engineering_cannot_read_account() {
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
        .get_or_create_account("0xops-wave5-eng")
        .await
        .unwrap()
        .0
        .id;
    let (status, body) = get(&world, &engineering, &format!("/ops/accounts/{account}")).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(code(&body), "ROLE_FORBIDDEN");
}

#[tokio::test]
async fn tighten_account_limits_one_person_loosen_needs_second() {
    let world = world().await;
    let token = login(&world, &world.address_a, &world.secret_a).await;
    let account = world
        .db
        .get_or_create_account("0xops-wave5-risk")
        .await
        .unwrap()
        .0
        .id;
    let (status, body) = post(
        &world,
        &token,
        "/ops/accounts/risk-limits",
        json!({
            "account_id": account,
            "max_order_quote": "1000",
            "max_open_orders": 5,
            "max_orders_per_minute": 5,
            "max_daily_loss_quote": "1000",
            "price_band_bps": 100,
            "api_read_per_10s": 10,
            "api_trade_per_10s": 10,
            "reason": "siết hạn mức",
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (status, detail) = get(&world, &token, &format!("/ops/accounts/{account}")).await;
    assert_eq!(status, 200, "{detail}");
    assert_eq!(detail["risk_limits"]["max_open_orders"], 5);

    let (status, loosen) = post(
        &world,
        &token,
        "/ops/accounts/risk-limits",
        json!({
            "account_id": account,
            "max_order_quote": "2000",
            "max_open_orders": 8,
            "max_orders_per_minute": 8,
            "max_daily_loss_quote": "2000",
            "price_band_bps": 200,
            "api_read_per_10s": 20,
            "api_trade_per_10s": 20,
            "reason": "nới hạn mức",
        }),
    )
    .await;
    assert_eq!(status, 409, "{loosen}");
    assert!(
        code(&loosen) == "RISK_CAP_LOOSEN" || code(&loosen) == "APPROVAL_NEEDS_SECOND",
        "{loosen}"
    );

    let peer = login(&world, &world.address_b, &world.secret_b).await;
    let (status, second) = post(
        &world,
        &peer,
        "/ops/accounts/risk-limits",
        json!({
            "account_id": account,
            "max_order_quote": "2000",
            "max_open_orders": 8,
            "max_orders_per_minute": 8,
            "max_daily_loss_quote": "2000",
            "price_band_bps": 200,
            "api_read_per_10s": 20,
            "api_trade_per_10s": 20,
            "reason": "nới hạn mức",
        }),
    )
    .await;
    assert_eq!(status, 200, "{second}");
}
