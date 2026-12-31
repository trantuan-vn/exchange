//! Spec 13 wave 2: session revoke, staff directory for two-person doors, halt_clear gate.
//! `cargo test -p backend --features test-tools --test ops_wave2_tests`

use std::sync::Once;

use backend::auth;
use backend::db::Db;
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
            std::env::temp_dir().join("exchange-kyc-ops-wave2"),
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
}

async fn world() -> World {
    ensure_vn_env();
    let server = TestServer::start().await.expect("server");
    let db = server.db().clone();
    db.create_token("VND".into(), 0, "Dong".into())
        .await
        .expect("vnd");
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
        "reconciliation",
        "legal",
        "compliance",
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

#[tokio::test]
async fn logout_revokes_the_staff_session() {
    let world = world().await;
    let token = login(&world, &world.address_a, &world.secret_a).await;
    let response = client()
        .delete(format!("{}/ops/session", world.server.ops_url))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let (status, body) = get(&world, &token, "/ops/today").await;
    assert_eq!(status, 401, "{body}");
}

#[tokio::test]
async fn staff_directory_hides_signing_address_from_support() {
    let world = world().await;
    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, body) = get(&world, &support, "/ops/staff").await;
    assert_eq!(status, 200, "{body}");
    let rows = body["staff"].as_array().expect("staff");
    assert!(!rows.is_empty());
    assert!(rows[0].get("signing_address").is_none(), "{body}");
    assert!(rows
        .iter()
        .any(|row| row["id"] == world.staff.to_string() || row["display_name"] == "An"));

    let legal = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = get(&world, &legal, "/ops/staff").await;
    assert_eq!(status, 200, "{body}");
    let rows = body["staff"].as_array().expect("staff");
    assert!(
        rows.iter().any(|row| row.get("signing_address").is_some()),
        "{body}"
    );
}

#[tokio::test]
async fn halt_clear_refuses_when_reconciliation_is_dirty() {
    let world = world().await;
    sqlx::query(
        "INSERT INTO asset_controls (venue_id, token_ticker, credits_enabled, withdrawals_enabled)
         VALUES ('vn', 'VND', FALSE, FALSE)
         ON CONFLICT (venue_id, token_ticker) DO UPDATE SET credits_enabled = FALSE, withdrawals_enabled = FALSE",
    )
    .execute(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO reconciliations (venue_id, token_ticker, chain_or_bank_balance, custody_or_bank_net, claim_gap, clean, at)
         VALUES ('vn', 'VND', 0, 1, 1, FALSE, NOW())",
    )
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let token = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = post(
        &world,
        &token,
        "/ops/halts/clear",
        json!({ "token": "VND", "actor_b": world.staff_b }),
    )
    .await;
    assert_ne!(status, 200, "{body}");
}
