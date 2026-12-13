//! Phase F gates. Requires Docker.
//! `cargo test -p backend --features test-tools --test phase_f_tests -- --test-threads=1`

use std::sync::Mutex;

use backend::boot;
use backend::db::Db;
use backend::models::domain::InvestorScope;
use backend::ops;
use backend::venue;
use chrono::Utc;
use exchange_test_utils::{TestDb, TestServer};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

static GATE: Mutex<()> = Mutex::new(());

fn hold() -> std::sync::MutexGuard<'static, ()> {
    GATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn use_venue(id: &str) {
    venue::set_for_test(id);
}

async fn database() -> TestDb {
    TestDb::setup().await.expect("db")
}

async fn staff_pair(db: &Db, book: &str) -> (Uuid, Uuid) {
    let a = db.insert_staff_member(book, "Legal", None).await.unwrap();
    let b = db
        .insert_staff_member(book, "Engineering", None)
        .await
        .unwrap();
    grant(db, a, b, "legal").await;
    grant(db, b, a, "engineering").await;
    (a, b)
}

async fn grant(db: &Db, staff: Uuid, other: Uuid, role: &str) {
    sqlx::query(
        "INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b)
         VALUES ($1, $2::staff_role, 'grant', $3, $4)",
    )
    .bind(staff)
    .bind(role)
    .bind(other)
    .bind(staff)
    .execute(&db.postgres)
    .await
    .unwrap();
}

async fn seed_intl(db: &Db) {
    sqlx::query("INSERT INTO venues (id) VALUES ('intl') ON CONFLICT DO NOTHING")
        .execute(&db.postgres)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE venues
         SET regime = 'licensed_foreign', quote_ticker = 'USDC', quote_kind = 'crypto',
             quote_decimals = 6, data_region = 'fixture-intl', retention_years = 7
         WHERE id = 'intl'",
    )
    .execute(&db.postgres)
    .await
    .unwrap();
    db.create_token("USDC".into(), 6, "USD Coin".into())
        .await
        .unwrap();
    db.create_token("BTC".into(), 8, "Bitcoin".into())
        .await
        .unwrap();
}

#[tokio::test]
async fn split_1_unsealed_book_is_refused() {
    let _lock = hold();
    use_venue("vn");
    let test = database().await;
    let db = &test.db;
    let err = boot::reject_unsealed(db).await.unwrap_err();
    assert_eq!(err, "VENUE_UNSEALED");
    let (a, b) = staff_pair(db, "vn").await;
    ops::seal_venue(db, a, b, None).await.expect("seal vn");
    assert!(boot::reject_unsealed(db).await.is_ok());
}

#[tokio::test]
async fn split_1_extra_database_url_exits() {
    let _lock = hold();
    use_venue("vn");
    std::env::set_var("DATABASE_URL_INTL", "");
    let err = boot::reject_extra_database().unwrap_err();
    std::env::remove_var("DATABASE_URL_INTL");
    assert_eq!(err, "EXTRA_DATABASE");
    use_venue("internal");
    std::env::set_var("DATABASE_URL_INTL", "");
    assert!(boot::reject_extra_database().is_ok());
    std::env::remove_var("DATABASE_URL_INTL");
}

#[tokio::test]
async fn quote_f_profile_and_vnd() {
    let _lock = hold();
    let test = database().await;
    let db = &test.db;
    seed_intl(db).await;
    db.create_token("VND".into(), 0, "Dong".into())
        .await
        .unwrap();
    use_venue("intl");
    let err = db
        .create_market(
            "BTC".into(),
            "VND".into(),
            1,
            1,
            1,
            0,
            0,
            0,
            Some(InvestorScope::AnyVerified),
        )
        .await
        .unwrap_err();
    assert_eq!(err.error_code(), "QUOTE_NOT_PROFILE");
    let err = db
        .create_market(
            "BTC".into(),
            "USDC".into(),
            1,
            1,
            1,
            0,
            0,
            0,
            Some(InvestorScope::ForeignOnly),
        )
        .await
        .unwrap_err();
    assert_eq!(err.error_code(), "SCOPE_VN_ONLY");
    let market = db
        .create_market(
            "BTC".into(),
            "USDC".into(),
            1,
            1,
            1,
            0,
            0,
            0,
            Some(InvestorScope::AnyVerified),
        )
        .await
        .unwrap();
    assert_eq!(
        market.status,
        backend::models::domain::MarketStatus::PendingNotice
    );
    use_venue("vn");
    let err = db
        .create_market(
            "BTC".into(),
            "USDC".into(),
            1,
            1,
            1,
            0,
            0,
            0,
            Some(InvestorScope::AnyVerified),
        )
        .await
        .unwrap_err();
    assert_eq!(err.error_code(), "QUOTE_NOT_VND");
}

#[tokio::test]
async fn tax_f_regime_and_rounding() {
    let _lock = hold();
    let test = database().await;
    let db = &test.db;
    seed_intl(db).await;
    let (a, b) = staff_pair(db, "vn").await;
    grant(db, b, a, "reconciliation").await;
    use_venue("vn");
    let err = ops::tax_policy(db, a, b, 100, Utc::now())
        .await
        .unwrap_err();
    assert_eq!(err.error_code(), "TAX_REGIME");
    let (legal, recon) = staff_pair(db, "intl").await;
    grant(db, recon, legal, "reconciliation").await;
    use_venue("intl");
    ops::tax_policy(db, legal, recon, 100, Utc::now())
        .await
        .unwrap();
    let tax =
        backend::ledger::money::tax(10_000, 100, backend::ledger::money::Rounding::Up).unwrap();
    assert_eq!(tax, 100);
}

#[tokio::test]
async fn lev_1_rejects_margin_fields() {
    let _lock = hold();
    use_venue("internal");
    let server = TestServer::start().await.unwrap();
    let response = reqwest::Client::new()
        .post(server.url("/api/trade"))
        .json(&json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": "BTC/USDC",
            "side": "sell",
            "order_type": "limit",
            "price": "1",
            "size": "1",
            "leverage": "2"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    let body: serde_json::Value = response.json().await.unwrap();
    assert_eq!(body["code"], "PRODUCT_OUT_OF_SCOPE");
}

#[tokio::test]
async fn gate_f_regime_and_missing_cell() {
    let _lock = hold();
    let test = database().await;
    let db = &test.db;
    seed_intl(db).await;
    let (a, b) = staff_pair(db, "vn").await;
    use_venue("vn");
    let err = ops::foreign_arm(db, a, b).await.unwrap_err();
    assert_eq!(err.error_code(), "REGIME_GATE");
    let (legal, eng) = staff_pair(db, "intl").await;
    use_venue("intl");
    let err = ops::pilot_arm(db, legal, eng).await.unwrap_err();
    assert_eq!(err.error_code(), "REGIME_GATE");
    ops::foreign_authorization(
        db,
        legal,
        eng,
        Some("fixture-license"),
        None,
        Some("cold-key"),
        Some("pentest"),
        Some("logs"),
        None,
        true,
    )
    .await
    .unwrap();
    let err = ops::foreign_arm(db, legal, eng).await.unwrap_err();
    assert_eq!(err.error_code(), "FOREIGN_BLOCKED");
    assert_eq!(err.to_string(), "region");
}

#[tokio::test]
async fn iso_6a_vn_credentials_miss_the_other_book() {
    let _lock = hold();
    use_venue("vn");
    let server = TestServer::start().await.unwrap();
    let db = server.db().clone();
    let (account, _) = db
        .get_or_create_account("0x1111111111111111111111111111111111111111")
        .await
        .unwrap();
    let token = "vn-session-token";
    let hash = Sha256::digest(token.as_bytes());
    db.create_session(
        account.id,
        hash.as_slice(),
        Utc::now() + chrono::Duration::hours(1),
        None,
        None,
    )
    .await
    .unwrap();
    let secret = format!("exk.vn.{}", "ab".repeat(32));
    let key_hash = Sha256::digest(secret.as_bytes());
    sqlx::query(
        "INSERT INTO api_keys (
            id, account_id, venue_id, label, key_id, secret_ciphertext,
            can_read, can_trade, ip_allowlist, key_hash, prefix
         ) VALUES ($1, $2, 'vn', 'iso', $3, $4, TRUE, FALSE, '{}', $5, 'abababab')",
    )
    .bind(Uuid::new_v4())
    .bind(account.id)
    .bind(format!("exk_{}", &secret[secret.len() - 16..]))
    .bind(vec![1u8, 2, 3])
    .bind(key_hash.as_slice())
    .execute(&db.postgres)
    .await
    .unwrap();
    let staff = db.insert_staff_member("vn", "Staff", None).await.unwrap();
    let staff_token = "vn-staff-token";
    let staff_hash = Sha256::digest(staff_token.as_bytes());
    sqlx::query(
        "INSERT INTO staff_sessions (staff_id, venue_id, token_hash, expires_at)
         VALUES ($1, 'vn', $2, $3)",
    )
    .bind(staff)
    .bind(staff_hash.as_slice())
    .bind(Utc::now() + chrono::Duration::hours(1))
    .execute(&db.postgres)
    .await
    .unwrap();

    use_venue("intl");
    let client = reqwest::Client::new();
    let trade = json!({
        "type": "place_order",
        "command_id": Uuid::new_v4(),
        "market_id": "BTC/USDC",
        "side": "sell",
        "order_type": "limit",
        "price": "1",
        "size": "1"
    });
    let session = client
        .post(server.url("/api/trade"))
        .bearer_auth(token)
        .json(&trade)
        .send()
        .await
        .unwrap();
    assert_eq!(session.status(), 401);
    let key = client
        .post(server.url("/api/trade"))
        .header("X-Api-Key", &secret)
        .json(&trade)
        .send()
        .await
        .unwrap();
    assert_eq!(key.status(), 401);
    let mut command = trade.clone();
    command["venue_id"] = json!("vn");
    let signed = client
        .post(server.url("/api/trade"))
        .json(&command)
        .send()
        .await
        .unwrap();
    assert_eq!(signed.status(), 401);
    let staff_call = client
        .post(server.url("/api/trade"))
        .bearer_auth(staff_token)
        .json(&trade)
        .send()
        .await
        .unwrap();
    assert_eq!(staff_call.status(), 401);
}

#[tokio::test]
async fn xfer_1_consent_is_required() {
    let _lock = hold();
    use_venue("vn");
    std::env::set_var("PII_KEY", "11".repeat(32));
    std::env::set_var("PII_HMAC_KEY", "22".repeat(32));
    let test = database().await;
    let db = &test.db;
    let (account, _) = db
        .get_or_create_account("0x2222222222222222222222222222222222222222")
        .await
        .unwrap();
    let keys = backend::kyc::keys().unwrap();
    let err = backend::kyc::transfer::export_package(
        db,
        &keys,
        &account,
        Uuid::new_v4(),
        &"33".repeat(32),
    )
    .await
    .unwrap_err();
    assert_eq!(err.error_code(), "CONSENT_REQUIRED");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM kyc_exports")
        .fetch_one(&db.postgres)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn res_1_region_must_match() {
    let _lock = hold();
    let test = database().await;
    let db = &test.db;
    seed_intl(db).await;
    let (a, b) = staff_pair(db, "intl").await;
    use_venue("intl");
    ops::seal_venue(
        db,
        a,
        b,
        Some(ops::SealProfile {
            quote_ticker: "USDC".into(),
            quote_kind: "crypto".into(),
            quote_decimals: 6,
            data_region: "fixture-intl".into(),
            retention_years: 7,
        }),
    )
    .await
    .unwrap();
    std::env::set_var("DATA_REGION", "vn");
    std::env::set_var("BACKUP_REGION", "fixture-intl");
    std::env::set_var("CLICKHOUSE_DATABASE", "exchange_intl");
    let dir = std::env::temp_dir().join(format!("kyc-f-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("KYC_STORE", &dir);
    let err = boot::reject_residency(db).await.unwrap_err();
    assert_eq!(err, "REGION_MISMATCH");
    std::env::set_var("DATA_REGION", "fixture-intl");
    std::env::set_var("BACKUP_REGION", "fixture-intl");
    assert!(boot::reject_residency(db).await.is_ok());
    std::env::set_var("CLICKHOUSE_DATABASE", "exchange_vn");
    let err = boot::reject_residency(db).await.unwrap_err();
    assert_eq!(err, "CH_VENUE");
}
