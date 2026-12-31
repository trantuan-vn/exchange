//! Phase D gates. Requires Docker. Run with:
//! `cargo test -p backend --features test-tools --test phase_d_tests`

use std::sync::Once;

use backend::auth;
use backend::custody::{
    self, policy,
    sim::{self, SimChain, SimObservation},
};
use backend::db::kyc::NewScreeningResult;
use backend::db::ledger::{LedgerAccount, LedgerLine};
use backend::db::Db;
use backend::errors::ExchangeError;
use backend::fiat::{self, StatementLine};
use backend::kyc::{self, documents};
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
            std::env::temp_dir().join("exchange-kyc-phase-d"),
        );
        std::env::remove_var("TRUST_PROXY");
    });
    assert_eq!(venue::id(), venue::VN);
}

fn code(error: sqlx::Error) -> String {
    ExchangeError::from_raised(error).error_code()
}

struct World {
    server: TestServer,
    db: Db,
    staff: Uuid,
    staff_b: Uuid,
    address_a: String,
    secret_a: Vec<u8>,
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
    let (address_a, _) = auth::sign_personal(&secret_a, "a").unwrap();
    let (address_b, _) = auth::sign_personal(&secret_b, "b").unwrap();
    let staff = db
        .insert_staff_member(venue::VN, "An", None)
        .await
        .expect("staff");
    let staff_b = db
        .insert_staff_member(venue::VN, "Binh", None)
        .await
        .expect("staff b");
    sqlx::query("UPDATE staff_members SET signing_address = $1 WHERE id = $2")
        .bind(&address_a)
        .bind(staff)
        .execute(&db.postgres)
        .await
        .unwrap();
    sqlx::query("UPDATE staff_members SET signing_address = $1 WHERE id = $2")
        .bind(&address_b)
        .bind(staff_b)
        .execute(&db.postgres)
        .await
        .unwrap();
    for role in [
        "kyc",
        "withdrawals",
        "market",
        "reconciliation",
        "compliance",
        "legal",
        "support",
    ] {
        grant(&db, staff, staff_b, role).await;
        grant(&db, staff_b, staff, role).await;
    }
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
        address_a,
        secret_a,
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

async fn staff_token(world: &World) -> String {
    let issued = Utc::now().timestamp_millis();
    let nonce = Uuid::new_v4().simple().to_string();
    let message = ops::ops_message(&world.address_a, &nonce, issued);
    let (_, signature) = auth::sign_personal(&world.secret_a, &message).unwrap();
    let response = client()
        .post(format!("{}/ops/session", world.server.ops_url))
        .json(&json!({
            "signing_address": world.address_a,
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

async fn account(db: &Db, label: &str) -> Uuid {
    let (account, _) = db
        .get_or_create_account(&format!("0x{label}"))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE accounts SET status = 'approved', investor_class = 'domestic' WHERE id = $1",
    )
    .bind(account.id)
    .execute(&db.postgres)
    .await
    .unwrap();
    account.id
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

async fn place(
    url: &str,
    token: &str,
    market: &str,
    side: &str,
    price: &str,
    size: &str,
) -> (u16, String) {
    let response = client()
        .post(url)
        .bearer_auth(token)
        .json(&json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": market,
            "side": side,
            "order_type": "limit",
            "price": price,
            "size": size,
        }))
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();
    (status, body)
}

#[cfg(feature = "test-tools")]
#[test]
fn mint_1_vn_refuses_test_tools() {
    std::env::set_var("VENUE_ID", "vn");
    assert!(ops::reject_vn_test_tools().is_err());
}

#[cfg(not(feature = "test-tools"))]
#[tokio::test]
async fn mint_1_public_router_has_no_faucet() {
    ensure_vn_env();
    let server = TestServer::start().await.unwrap();
    let status = client()
        .post(server.url("/api/drip"))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, 404);
    let ops = client()
        .post(format!("{}/api/drip", server.ops_url))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(ops, 404);
}

#[tokio::test]
async fn iso_d_bearers_do_not_cross() {
    let world = world().await;
    let customer = helpers::open_session(&world.db, "0xiso").await.unwrap();
    let ops_status = client()
        .get(format!("{}/ops/kyc/queue", world.server.ops_url))
        .bearer_auth(&customer.token)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(ops_status, 401);
    let session = staff_token(&world).await;
    let trade = client()
        .post(world.server.url("/api/trade"))
        .bearer_auth(&session)
        .json(&json!({"type": "place_order", "command_id": Uuid::new_v4(), "market_id": world.market_id, "side": "buy", "order_type": "limit", "price": "1", "size": "1"}))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(trade, 401);
    grant(&world.db, world.staff, world.staff_b, "engineering").await;
    // A third staff with only engineering, created after the exempt pair, still must be forbidden.
    let engineer = world
        .db
        .insert_staff_member(venue::VN, "Eng", None)
        .await
        .unwrap();
    grant(&world.db, engineer, world.staff, "engineering").await;
    let error = sqlx::query("SELECT apply_account_status_pair($1, 'approved', $2, $3, 'ly do')")
        .bind(customer.account_id)
        .bind(engineer)
        .bind(world.staff)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(error), "ROLE_FORBIDDEN");
    let views: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_log WHERE action = 'kyc_view' AND actor_staff_id = $1",
    )
    .bind(engineer)
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert_eq!(views, 0);
}

#[tokio::test]
async fn dual_1_and_res_d() {
    let world = world().await;
    let announced = Utc::now();
    let effective = announced + Duration::days(31);
    let proposal: Uuid =
        sqlx::query_scalar("SELECT fee_schedule_propose('vn', $1, 12, 12, 0, $2, $3, $4)")
            .bind(&world.market_id)
            .bind(announced)
            .bind(effective)
            .bind(world.staff)
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    let error = sqlx::query("SELECT fee_schedule_approve($1, $2)")
        .bind(proposal)
        .bind(world.staff)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(error), "SELF_APPROVAL");
    let schedules: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM fee_schedules WHERE venue_id = 'vn' AND opening = FALSE",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert_eq!(schedules, 0);

    let account_id = pep_account(&world.db).await;
    let error = sqlx::query("SELECT apply_account_status($1, 'approved', $2, 'duyet')")
        .bind(account_id)
        .bind(world.staff)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(error), "APPROVAL_NEEDS_SECOND");
    sqlx::query("SELECT apply_account_status_pair($1, 'approved', $2, $3, 'duyet')")
        .bind(account_id)
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap();

    let mut tx = world.db.begin_transaction().await.unwrap();
    sqlx::query("SET LOCAL ROLE exchange_ops")
        .execute(&mut *tx)
        .await
        .unwrap();
    let denied = sqlx::query("SELECT halt_clear('vn', 'VND', $1)")
        .bind(world.staff)
        .execute(&mut *tx)
        .await;
    assert!(denied.is_err(), "one-actor halt_clear is not callable");

    let restricted = account(&world.db, "resd").await;
    let system: Uuid =
        sqlx::query_scalar("SELECT id FROM staff_members WHERE venue_id = 'vn' AND is_system")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    sqlx::query("UPDATE accounts SET status = 'restricted' WHERE id = $1")
        .bind(restricted)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO account_status_events (account_id, status, actor_staff_id, reason) VALUES ($1, 'restricted', $2, 'surveillance_sanctions')",
    )
    .bind(restricted)
    .bind(system)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let error = sqlx::query("SELECT apply_account_status($1, 'approved', $2, 'mo lai')")
        .bind(restricted)
        .bind(world.staff)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(error), "APPROVAL_NEEDS_SECOND");
    let app = screening(&world.db, restricted, "clear").await;
    let _ = app;
    sqlx::query("SELECT apply_account_status_pair($1, 'approved', $2, $3, 'mo lai')")
        .bind(restricted)
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    let status: String = sqlx::query_scalar("SELECT status::text FROM accounts WHERE id = $1")
        .bind(restricted)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(status, "approved");
}

async fn pep_account(db: &Db) -> Uuid {
    let id = account(db, "pep").await;
    sqlx::query("UPDATE accounts SET status = 'in_review' WHERE id = $1")
        .bind(id)
        .execute(&db.postgres)
        .await
        .unwrap();
    screening(db, id, "hit_pep").await;
    id
}

async fn screening(db: &Db, account_id: Uuid, outcome: &str) -> Uuid {
    let party: Uuid = sqlx::query_scalar(
        "INSERT INTO parties (venue_id, account_id, kind, id_hmac) VALUES ('vn', $1, 'vn_individual', $2) RETURNING id",
    )
    .bind(account_id)
    .bind(Uuid::new_v4().as_bytes())
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    let application: Uuid = sqlx::query_scalar(
        "INSERT INTO kyc_applications (account_id, party_id) VALUES ($1, $2) RETURNING id",
    )
    .bind(account_id)
    .bind(party)
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    for kind in ["face", "id_back", "id_front"] {
        sqlx::query(
            "INSERT INTO kyc_documents (account_id, application_id, kind, content_type, plaintext_sha256, sealed_sha256, byte_length)
             VALUES ($1, $2, $3, 'image/jpeg', $4, $4, 4)",
        )
        .bind(account_id)
        .bind(application)
        .bind(kind)
        .bind(vec![1u8, 2, 3, 4])
        .execute(&db.postgres)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO screening_results (application_id, list_name, list_version, outcome, decided_by) VALUES ($1, 'list', '1', $2::screening_outcome, $3)",
    )
    .bind(application)
    .bind(outcome)
    .bind(sqlx::query_scalar::<_, Uuid>("SELECT id FROM staff_members WHERE venue_id = 'vn' AND is_system").fetch_one(&db.postgres).await.unwrap())
    .execute(&db.postgres)
    .await
    .unwrap();
    application
}

#[tokio::test]
async fn proc_1_and_cmp_1() {
    let world = world().await;
    let hash = ops::sha256(&ops::read_procedure("complaints").unwrap());
    sqlx::query("SELECT procedure_insert('vn', 'complaints', $1, 'issued', 'MOF-1', $2, $3)")
        .bind(hash.as_slice())
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    sqlx::query("SELECT procedure_insert('vn', 'aml', $1, 'issued', 'MOF-2', $2, $3)")
        .bind(ops::sha256(&ops::read_procedure("aml").unwrap()).as_slice())
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    let body = client()
        .get(world.server.url("/api/procedures/complaints"))
        .send()
        .await
        .unwrap();
    assert_eq!(body.status(), 200);
    let json: Value = body.json().await.unwrap();
    assert!(json["body"].as_str().unwrap().contains("Khiếu nại"));
    let aml = client()
        .get(world.server.url("/api/procedures/aml"))
        .send()
        .await
        .unwrap();
    assert_eq!(aml.status(), 404);
    let rejected =
        sqlx::query("SELECT procedure_insert('vn', 'trading', $1, 'issued', '', $2, $3)")
            .bind(ops::sha256(&ops::read_procedure("trading").unwrap()).as_slice())
            .bind(world.staff)
            .bind(world.staff_b)
            .execute(&world.db.postgres)
            .await;
    assert!(rejected.is_err());

    let owner = helpers::open_session(&world.db, "0xcmp1").await.unwrap();
    let other = helpers::open_session(&world.db, "0xcmp2").await.unwrap();
    let opened = client()
        .post(world.server.url("/api/complaints"))
        .bearer_auth(&owner.token)
        .json(&json!({"subject": "Phi", "body": format!("Nho {}", "Binh")}))
        .send()
        .await
        .unwrap();
    assert_eq!(opened.status(), 200);
    let opened: Value = opened.json().await.unwrap();
    let id = opened["id"].as_str().unwrap();
    assert!(opened["code"].as_str().unwrap().starts_with("KN-"));
    let foreign = client()
        .get(world.server.url(&format!("/api/complaints/{id}")))
        .bearer_auth(&other.token)
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), 404);
    let conflict = sqlx::query("SELECT complaint_assign($1, $2)")
        .bind(Uuid::parse_str(id).unwrap())
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(conflict), "COMPLAINT_CONFLICT");
    sqlx::query("SELECT complaint_resolve($1, $2, 'upheld', 'Da tra loi')")
        .bind(Uuid::parse_str(id).unwrap())
        .bind(world.staff)
        .execute(&world.db.postgres)
        .await
        .unwrap();
}

#[tokio::test]
async fn pack_1_and_swp_d() {
    let world = world().await;
    let inside = std::env::temp_dir();
    let err = ops::licensing_pack(
        &world.db,
        std::path::Path::new(&format!("{}/nope", env!("CARGO_MANIFEST_DIR"))),
    )
    .await;
    assert!(err.is_err());
    let out = inside.join(format!("pack-{}", Uuid::new_v4()));
    ops::licensing_pack(&world.db, &out).await.unwrap();
    let gaps: Value =
        serde_json::from_slice(&std::fs::read(out.join("gaps.json")).unwrap()).unwrap();
    assert!(gaps["assessment_ref"].is_null());
    assert!(gaps["pentest_ref"].is_null());
    let text = String::from_utf8(std::fs::read(out.join("gaps.json")).unwrap()).unwrap();
    assert!(!text.contains("đạt cấp độ 4"));
    let method = std::fs::read_to_string(ops::repo_root().join("docs/ops/cap-do-4.md")).unwrap();
    assert!(!method.contains("đạt cấp độ 4"));

    let seller = account(&world.db, "seller").await;
    world.db.credit_opening(seller, "VND", 1_000).await.unwrap();
    let mut tx = world.db.begin_transaction().await.unwrap();
    world
        .db
        .post_ledger(
            &mut tx,
            Uuid::new_v4(),
            Uuid::new_v4(),
            "trade",
            &[
                LedgerLine::debit(LedgerAccount::ClientAvailable, Some(seller), "VND", 100),
                LedgerLine::credit(LedgerAccount::Fee, None, "VND", 100),
            ],
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let before = world.db.get_balance(seller, "VND").await.unwrap().available;
    let error = sqlx::query("SELECT sweep_request('vn', 'fee', 101, $1, $2)")
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(error), "SWEEP_EXCEEDS");
    let id = ops::request_sweep(&world.db, "fee", 100, world.staff, world.staff_b)
        .await
        .unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM sweep_requests WHERE id = $1")
        .bind(id)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(status, "awaiting_bank");
    let bank_before: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(debit - credit), 0)::text FROM ledger_entries WHERE account = 'bank_client' AND token_ticker = 'VND'",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert!(ops::post_ready(&world.db).await.unwrap().is_empty());
    let reference: String =
        sqlx::query_scalar("SELECT reference FROM sweep_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    for (purpose, amount) in [("client", "-100"), ("fee_tax", "100")] {
        let bank: Uuid = sqlx::query_scalar(
            "INSERT INTO venue_bank_accounts (venue_id, purpose, account_ciphertext, account_hmac)
             VALUES ('vn', $1::bank_purpose, $2, $3) RETURNING id",
        )
        .bind(purpose)
        .bind(vec![1u8, 2, 3])
        .bind(purpose.as_bytes())
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO bank_statement_lines (venue_bank_account_id, bank_ref, amount, narrative, status)
             VALUES ($1, $2, $3::numeric, $4, 'imported')",
        )
        .bind(bank)
        .bind(format!("{purpose}-1"))
        .bind(amount)
        .bind(&reference)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    }
    let posted = ops::post_ready(&world.db).await.unwrap();
    assert_eq!(posted.len(), 1);
    let again = ops::post_ready(&world.db).await.unwrap();
    assert!(again.is_empty());
    let tx_id: Uuid = sqlx::query_scalar("SELECT tx_id FROM sweep_requests WHERE id = $1")
        .bind(id)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(tx_id, posted[0]);
    let fee_tax: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(debit - credit), 0)::text FROM ledger_entries WHERE account = 'bank_fee_tax' AND business_code = 'fee_sweep'",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert_eq!(fee_tax, "100");
    let bank_after: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(debit - credit), 0)::text FROM ledger_entries WHERE account = 'bank_client' AND token_ticker = 'VND'",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert_eq!(
        bank_after.parse::<i128>().unwrap(),
        bank_before.parse::<i128>().unwrap() - 100
    );
    assert_eq!(
        world.db.get_balance(seller, "VND").await.unwrap().available,
        before
    );
}

#[tokio::test]
async fn can_1_clo_1_brk_1_book_1() {
    let world = world().await;
    let buyer = account(&world.db, "buyer").await;
    world.db.credit_opening(buyer, "VND", 10_000).await.unwrap();
    world.db.credit_opening(buyer, "BASE", 10).await.unwrap();
    let token = helpers::open_session(&world.db, "0xbuyer")
        .await
        .unwrap()
        .token;
    let url = world.server.url("/api/trade");
    let resting = place(&url, &token, &world.market_id, "buy", "10", "2").await;
    assert_eq!(resting.0, 200, "{}", resting.1);
    let err = ops::cancel_open_orders(
        &world.db,
        &world.market_id,
        world.staff,
        world.staff_b,
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(err.error_code(), "MARKET_NOT_HALTED");
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE market_id = $1 AND status = 'pending'",
    )
    .bind(&world.market_id)
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert_eq!(open, 1);
    sqlx::query("SELECT apply_market_status($1, 'halt', $2, NULL, 'ngat')")
        .bind(&world.market_id)
        .bind(world.staff)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    let same = sqlx::query("SELECT apply_market_status($1, 'trading', $2, NULL, 'mo')")
        .bind(&world.market_id)
        .bind(world.staff)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(same), "SELF_APPROVAL");
    let cancelled = ops::cancel_open_orders(
        &world.db,
        &world.market_id,
        world.staff,
        world.staff_b,
        Some(&world.server.test_engine.engine_tx),
    )
    .await
    .unwrap();
    assert_eq!(cancelled.cancelled, 1);
    let status: String = sqlx::query_scalar("SELECT status::text FROM orders WHERE market_id = $1")
        .bind(&world.market_id)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(status, "cancelled");

    sqlx::query("UPDATE accounts SET status = 'restricted', close_only = FALSE WHERE id = $1")
        .bind(buyer)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    sqlx::query("UPDATE markets SET status = 'trading' WHERE id = $1")
        .bind(&world.market_id)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    let (sell_status, sell_body) = place(&url, &token, &world.market_id, "sell", "10", "1").await;
    assert_ne!(sell_status, 200, "{sell_body}");
    assert!(sell_body.contains("ACCOUNT_NOT_APPROVED") || sell_body.contains("not approved"));
    sqlx::query("UPDATE accounts SET close_only = TRUE WHERE id = $1")
        .bind(buyer)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    let (sell_status, sell_body) = place(&url, &token, &world.market_id, "sell", "10", "1").await;
    assert_eq!(sell_status, 200, "{sell_body}");
    let (buy_status, buy_body) = place(&url, &token, &world.market_id, "buy", "9", "1").await;
    assert_ne!(buy_status, 200, "{buy_body}");
    assert!(
        buy_body.contains("ORDER_NOT_CLOSING") || buy_body.contains("does not close"),
        "{buy_body}"
    );
    let device: Uuid = sqlx::query_scalar(
        "INSERT INTO devices (account_id, user_agent, ua_hash) VALUES ($1, 'ua', $2) RETURNING id",
    )
    .bind(buyer)
    .bind(vec![9u8; 32])
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    let account = world.db.get_account(buyer).await.unwrap();
    let withdraw = backend::custody::withdrawals::request(
        &world.db,
        &account,
        &backend::custody::withdrawals::WithdrawalInput {
            command_id: Uuid::new_v4(),
            token: "VND".into(),
            amount: "1".into(),
            destination: "0123".into(),
            purpose: None,
            beneficiary: None,
        },
        &backend::custody::withdrawals::Origin {
            device_id: Some(device),
            client_ip: Some("127.0.0.1".into()),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(withdraw.error_code(), "ACCOUNT_NOT_APPROVED");

    sqlx::query("UPDATE markets SET status = 'trading' WHERE id = $1")
        .bind(&world.market_id)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO circuit_breakers (market_id, band_bps, window_seconds, effective_at, created_by) VALUES ($1, 1, 3600, $2, $3)",
    )
    .bind(&world.market_id)
    .bind(Utc::now() - Duration::hours(1))
    .bind(world.staff)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    insert_trade(&world, buyer, account_id_other(&world).await, 100, 1).await;
    insert_trade(&world, buyer, account_id_other(&world).await, 102, 1).await;
    ops::circuit_after_trade(&world.db, &world.market_id)
        .await
        .unwrap();
    let halted: String = sqlx::query_scalar("SELECT status::text FROM markets WHERE id = $1")
        .bind(&world.market_id)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(halted, "halt");
    let prints: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trades WHERE market_id = $1")
        .bind(&world.market_id)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert!(prints >= 2);
}

async fn account_id_other(world: &World) -> Uuid {
    account(&world.db, "other").await
}

async fn insert_trade(world: &World, buyer: Uuid, seller: Uuid, price: u128, size: u128) {
    let buy: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (account_id, command_id, market_id, price, size, side, type, status, filled_size, created_at, updated_at, client_ip)
         VALUES ($1, $2, $3, $4::numeric, $5::numeric, 'buy', 'limit', 'filled', $5::numeric, NOW(), NOW(), '10.0.0.1') RETURNING id",
    )
    .bind(buyer)
    .bind(Uuid::new_v4())
    .bind(&world.market_id)
    .bind(price.to_string())
    .bind(size.to_string())
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    let sell: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (account_id, command_id, market_id, price, size, side, type, status, filled_size, created_at, updated_at, client_ip)
         VALUES ($1, $2, $3, $4::numeric, $5::numeric, 'sell', 'limit', 'filled', $5::numeric, NOW(), NOW(), '10.0.0.2') RETURNING id",
    )
    .bind(seller)
    .bind(Uuid::new_v4())
    .bind(&world.market_id)
    .bind(price.to_string())
    .bind(size.to_string())
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trades (market_id, buyer_order_id, seller_order_id, buyer_account_id, seller_account_id, price, size, quote_amount, side, timestamp, buyer_fee, seller_fee, maker_fee_bps_applied, taker_fee_bps_applied)
         VALUES ($1, $2, $3, $4, $5, $6::numeric, $7::numeric, $8::numeric, 'buy', NOW(), 0, 0, 0, 0)",
    )
    .bind(&world.market_id)
    .bind(buy)
    .bind(sell)
    .bind(buyer)
    .bind(seller)
    .bind(price.to_string())
    .bind(size.to_string())
    .bind((price * size).to_string())
    .execute(&world.db.postgres)
    .await
    .unwrap();
}

#[tokio::test]
async fn book_1_disclosure_gate() {
    let world = world().await;
    sqlx::query(
        "INSERT INTO asset_controls (venue_id, token_ticker, withdrawals_enabled, credits_enabled) VALUES ('vn', 'BASE', TRUE, TRUE)",
    )
    .execute(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO asset_policies (
            venue_id, token_ticker, confirmations_credit, confirmations_final, dust_atoms, min_withdrawal_atoms,
            gas_atoms, hot_per_tx, hot_daily, warm_per_tx, warm_daily, account_per_tx, account_daily,
            address_pattern, announced_at, effective_at, opening, created_by
         ) VALUES (
            'vn', 'BASE', 1, 2, 0, 1, 0, 1, 1, 1, 1, 1, 1, '.*', NOW(), NOW(), TRUE, $1
         )",
    )
    .bind(world.staff)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO reconciliations (venue_id, token_ticker, chain_or_bank_balance, custody_or_bank_net, claim_gap, clean)
         VALUES ('vn', 'BASE', 0, 0, 0, TRUE)",
    )
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let incident: Uuid = sqlx::query_scalar("SELECT book_halt('vn', $1, $2, TRUE, 'ngat so')")
        .bind(world.staff)
        .bind(world.staff_b)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    let status: String = sqlx::query_scalar("SELECT status::text FROM markets WHERE id = $1")
        .bind(&world.market_id)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(status, "halt");
    let enabled: bool = sqlx::query_scalar(
        "SELECT withdrawals_enabled FROM asset_controls WHERE venue_id = 'vn' AND token_ticker = 'BASE'",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert!(!enabled);
    let late = sqlx::query("SELECT book_resume('vn', $1, $2)")
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap_err();
    assert_eq!(code(late), "DISCLOSURE_LATE");
    sqlx::query("SELECT disclosure_publish('vn', 'incident', 'Su co', 'Noi dung', $1, NULL, $2, NULL, NULL, $3, $4)")
        .bind(ops::sha256(b"Noi dung").as_slice())
        .bind(incident)
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO reconciliations (venue_id, token_ticker, chain_or_bank_balance, custody_or_bank_net, claim_gap, clean)
         VALUES ('vn', 'BASE', 0, 0, 0, TRUE)",
    )
    .execute(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query("SELECT book_resume('vn', $1, $2)")
        .bind(world.staff)
        .bind(world.staff_b)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    let flag: bool =
        sqlx::query_scalar("SELECT trading_halted FROM venue_controls WHERE venue_id = 'vn'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert!(!flag);
    let status: String = sqlx::query_scalar("SELECT status::text FROM markets WHERE id = $1")
        .bind(&world.market_id)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(status, "halt");
    let enabled: bool = sqlx::query_scalar(
        "SELECT withdrawals_enabled FROM asset_controls WHERE venue_id = 'vn' AND token_ticker = 'BASE'",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert!(!enabled);
}

#[tokio::test]
async fn sur_1_to_6() {
    let world = world().await;
    let a = account(&world.db, "sura").await;
    let b = account(&world.db, "surb").await;
    sqlx::query(
        "INSERT INTO orders (account_id, command_id, market_id, price, size, side, type, status, filled_size, created_at, updated_at, client_ip)
         VALUES ($1, $2, $3, 10, 1, 'buy', 'limit', 'filled', 1, NOW(), NOW(), '9.9.9.9')",
    )
    .bind(a)
    .bind(Uuid::new_v4())
    .bind(&world.market_id)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    // wash uses the orders joined from the trade. Insert a matching pair with the same IP.
    let buy: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (account_id, command_id, market_id, price, size, side, type, status, filled_size, created_at, updated_at, client_ip)
         VALUES ($1, $2, $3, 10, 1, 'buy', 'limit', 'filled', 1, NOW(), NOW(), '8.8.8.8') RETURNING id",
    )
    .bind(a)
    .bind(Uuid::new_v4())
    .bind(&world.market_id)
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    let sell: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (account_id, command_id, market_id, price, size, side, type, status, filled_size, created_at, updated_at, client_ip)
         VALUES ($1, $2, $3, 10, 1, 'sell', 'limit', 'filled', 1, NOW(), NOW(), '8.8.8.8') RETURNING id",
    )
    .bind(b)
    .bind(Uuid::new_v4())
    .bind(&world.market_id)
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trades (market_id, buyer_order_id, seller_order_id, buyer_account_id, seller_account_id, price, size, quote_amount, side, timestamp, buyer_fee, seller_fee, maker_fee_bps_applied, taker_fee_bps_applied)
         VALUES ($1, $2, $3, $4, $5, 10, 1, 10, 'buy', NOW(), 0, 0, 0, 0)",
    )
    .bind(&world.market_id)
    .bind(buy)
    .bind(sell)
    .bind(a)
    .bind(b)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let books = backend::api::book_cache::BookCache::default();
    let created = ops::scan(&world.db, &books).await.unwrap();
    assert!(created >= 1);
    let wash: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM surveillance_alerts WHERE rule = 'wash'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert_eq!(wash, 1);
    ops::scan(&world.db, &books).await.unwrap();
    let wash_again: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM surveillance_alerts WHERE rule = 'wash'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert_eq!(wash_again, 1);

    // SUR-2 cancel burst. The cancelling account has no other orders, so the default 8000 bps ratio can fire.
    let canceller = account(&world.db, "surc").await;
    for _ in 0..5 {
        sqlx::query(
            "INSERT INTO orders (account_id, command_id, market_id, price, size, side, type, status, filled_size, created_at, updated_at)
             VALUES ($1, $2, $3, 10, 1, 'buy', 'limit', 'cancelled', 0, NOW(), NOW())",
        )
        .bind(canceller)
        .bind(Uuid::new_v4())
        .bind(&world.market_id)
        .execute(&world.db.postgres)
        .await
        .unwrap();
    }
    insert_trade(&world, a, b, 1000, 1).await;
    insert_trade(&world, a, b, 1100, 1).await;
    ops::scan(&world.db, &books).await.unwrap();
    let burst: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM surveillance_alerts WHERE rule = 'cancel_burst'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert_eq!(burst, 1);
    let status: String = sqlx::query_scalar("SELECT status::text FROM accounts WHERE id = $1")
        .bind(canceller)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(status, "approved");

    // SUR-3 five small prints, empty book.
    for price in [1000, 1010, 1020, 1030, 1100] {
        insert_trade(&world, a, b, price, 1).await;
    }
    ops::scan(&world.db, &books).await.unwrap();
    let push: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM surveillance_alerts WHERE rule = 'price_push'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert_eq!(push, 1);

    // SUR-5 shared device.
    for (label, hash_byte) in [("d1", 1u8), ("d2", 1u8), ("d3", 1u8)] {
        let id = account(&world.db, label).await;
        sqlx::query("INSERT INTO devices (account_id, user_agent, ua_hash, last_seen_at) VALUES ($1, 'same', $2, NOW())")
            .bind(id)
            .bind(vec![hash_byte; 32])
            .execute(&world.db.postgres)
            .await
            .unwrap();
    }
    ops::scan(&world.db, &books).await.unwrap();
    let shared: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM surveillance_alerts WHERE rule = 'shared_device'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert_eq!(shared, 1);

    // SUR-4. A withdrawal that left `requested` after a sanctioned counterparty deposit.
    let risky = account(&world.db, "risky").await;
    let source: Uuid = sqlx::query_scalar(
        "INSERT INTO chain_sources (venue_id, token_ticker, name) VALUES ('vn', 'BASE', 'sur') RETURNING id",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    let transfer: Uuid = sqlx::query_scalar(
        "INSERT INTO chain_transfers (venue_id, token_ticker, tx_hash, output_index, account_id, address, amount, status)
         VALUES ('vn', 'BASE', 'sur4-tx', 0, $1, 'sim1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 1, 'credited')
         RETURNING id",
    )
    .bind(risky)
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO chain_observations (source_id, token_ticker, tx_hash, output_index, block_hash, block_height, address, amount, tip_height, counterparty_address)
         VALUES ($1, 'BASE', 'sur4-tx', 0, 'b1', 1, 'sim1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 1, 1, '0xsanction')",
    )
    .bind(source)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO address_screenings (venue_id, token_ticker, address, list_name, list_version, outcome, decided_by)
         VALUES ('vn', 'BASE', '0xsanction', 'test-list', '2026-12', 'hit_sanctions', $1)",
    )
    .bind(world.staff)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let mut tx = world.db.begin_transaction().await.unwrap();
    world
        .db
        .post_ledger(
            &mut tx,
            Uuid::new_v4(),
            Uuid::new_v4(),
            "deposit_credit",
            &[
                LedgerLine::debit(LedgerAccount::Opening, None, "BASE", 1),
                LedgerLine::credit(LedgerAccount::ClientAvailable, Some(risky), "BASE", 1)
                    .with_chain_transfer(transfer),
            ],
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
    sqlx::query(
        "INSERT INTO withdrawal_requests (venue_id, account_id, token_ticker, amount, destination, status, command_id)
         VALUES ('vn', $1, 'BASE', 1, 'sim1bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 'approved', $2)",
    )
    .bind(risky)
    .bind(Uuid::new_v4())
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let open_order: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (account_id, command_id, market_id, price, size, side, type, status, filled_size, created_at, updated_at)
         VALUES ($1, $2, $3, 10, 1, 'sell', 'limit', 'pending', 0, NOW(), NOW()) RETURNING id",
    )
    .bind(risky)
    .bind(Uuid::new_v4())
    .bind(&world.market_id)
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    ops::scan(&world.db, &books).await.unwrap();
    ops::scan(&world.db, &books).await.unwrap();
    let risky_alerts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM surveillance_alerts WHERE rule = 'risky_withdraw'",
    )
    .fetch_one(&world.db.postgres)
    .await
    .unwrap();
    assert_eq!(risky_alerts, 1);
    let restricted: String = sqlx::query_scalar("SELECT status::text FROM accounts WHERE id = $1")
        .bind(risky)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(restricted, "restricted");
    let still: String = sqlx::query_scalar("SELECT status::text FROM orders WHERE id = $1")
        .bind(open_order)
        .fetch_one(&world.db.postgres)
        .await
        .unwrap();
    assert_eq!(still, "pending");

    // SUR-6. A VND withdrawal just under the travel-rule threshold, with a deposit and no trades.
    backend::custody::beneficiary::insert_fx_rate(
        &world.db,
        25_000,
        1,
        Utc::now() - Duration::days(1),
    )
    .await
    .unwrap();
    let passer = account(&world.db, "passer").await;
    let mut tx = world.db.begin_transaction().await.unwrap();
    world
        .db
        .post_ledger(
            &mut tx,
            Uuid::new_v4(),
            Uuid::new_v4(),
            "deposit_credit",
            &[
                LedgerLine::debit(LedgerAccount::Opening, None, "VND", 21_000_000),
                LedgerLine::credit(
                    LedgerAccount::ClientAvailable,
                    Some(passer),
                    "VND",
                    21_000_000,
                ),
            ],
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
    sqlx::query(
        "INSERT INTO withdrawal_requests (venue_id, account_id, token_ticker, amount, destination, status, command_id, purpose)
         VALUES ('vn', $1, 'VND', 21000000, '0123456789', 'approved', $2, 'chuyen')",
    )
    .bind(passer)
    .bind(Uuid::new_v4())
    .execute(&world.db.postgres)
    .await
    .unwrap();
    ops::scan(&world.db, &books).await.unwrap();
    ops::scan(&world.db, &books).await.unwrap();
    let passed: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM surveillance_alerts WHERE rule = 'pass_through'")
            .fetch_one(&world.db.postgres)
            .await
            .unwrap();
    assert_eq!(passed, 1);
}

fn day_http() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("day-1")
        .build()
        .unwrap()
}

async fn day_call(url: &str, token: Option<&str>, body: Option<Value>) -> (u16, Value) {
    let mut request = match &body {
        Some(_) => day_http().post(url),
        None => day_http().get(url),
    };
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(body) = &body {
        request = request.json(body);
    }
    let response = request.send().await.unwrap();
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    let value = serde_json::from_str(&text).unwrap_or(json!({ "raw": text }));
    (status, value)
}

fn day_ok(status: u16, body: &Value) -> &Value {
    assert_eq!(status, 200, "{body}");
    body
}

async fn day_login(url: &str, secret: &[u8], staff: bool) -> Value {
    let (address, _) = auth::sign_personal(secret, "addr").unwrap();
    let issued = Utc::now().timestamp_millis();
    let nonce = Uuid::new_v4().simple().to_string();
    let message = if staff {
        ops::ops_message(&address, &nonce, issued)
    } else {
        auth::session_message(&address, &nonce, issued)
    };
    let (_, signature) = auth::sign_personal(secret, &message).unwrap();
    let (status, body) = day_call(
        url,
        None,
        Some(json!({
            "signing_address": address,
            "nonce": nonce,
            "issued_at": issued,
            "signature": signature,
        })),
    )
    .await;
    day_ok(status, &body).clone()
}

async fn opening_net(db: &Db) -> String {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(debit - credit), 0)::text FROM ledger_entries WHERE venue_id = 'vn' AND account = 'opening'",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap()
}

async fn install_chain(db: &Db, token: &str, staff: Uuid) -> String {
    let opened = Utc::now() - Duration::hours(1);
    policy::insert_asset_policy(
        db,
        &policy::NewAssetPolicy {
            token_ticker: token.to_string(),
            confirmations_credit: 3,
            confirmations_final: 6,
            dust_atoms: 1,
            min_withdrawal_atoms: 1,
            gas_atoms: 1,
            hot_per_tx: 1_000_000,
            hot_daily: 3_000_000,
            warm_per_tx: 10_000_000,
            warm_daily: 20_000_000,
            account_per_tx: 1_000_000_000_000,
            account_daily: 1_000_000_000_000,
            recon_tolerance_atoms: 0,
            recon_max_age_seconds: 3600,
            requires_memo: false,
            address_pattern: "^sim1[0-9a-f]{32}$".to_string(),
            min_sources: 2,
            announced_at: opened,
            effective_at: opened,
            opening: true,
            created_by: staff,
            network: "sim".to_string(),
            network_id: "sim".to_string(),
            contract: None,
        },
    )
    .await
    .unwrap();
    for source in ["alpha", "beta"] {
        policy::insert_chain_source(db, token, source)
            .await
            .unwrap();
    }
    let treasury = format!("sim1{}", "dd".repeat(16));
    policy::insert_operating_address(db, token, "hot", &format!("sim1{}", "aa".repeat(16)))
        .await
        .unwrap();
    policy::insert_operating_address(db, token, "cold", &format!("sim1{}", "bb".repeat(16)))
        .await
        .unwrap();
    policy::insert_operating_address(db, token, "treasury", &treasury)
        .await
        .unwrap();
    policy::enable_custody(db, token, staff).await.unwrap();
    treasury
}

async fn credit_chain(
    db: &Db,
    token: &str,
    address: &str,
    memo: Option<String>,
    amount: u128,
    height: i32,
) {
    let tx_hash = format!("day-{token}-{height}");
    for source in ["alpha", "beta"] {
        sim::sim_observe(
            db,
            &SimObservation {
                source: source.to_string(),
                token: token.to_string(),
                tx_hash: tx_hash.clone(),
                output_index: 0,
                address: address.to_string(),
                memo: memo.clone(),
                amount,
                block_height: height,
                block_hash: format!("b{height}"),
                tip_height: height,
            },
        )
        .await
        .unwrap();
    }
    sim::sim_advance(db, token, height + 2).await.unwrap();
    custody::tick(db, &SimChain).await.unwrap();
}

/// DAY-1. Eleven steps on a `vn` book whose public router has no faucet.
#[tokio::test]
async fn day_1() {
    ensure_vn_env();
    let server = TestServer::start_day().await.expect("day server");
    let drip = day_http()
        .post(server.url("/api/drip"))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(drip, 404);
    let db = server.db().clone();
    db.create_token("VND".into(), 0, "Dong".into())
        .await
        .unwrap();
    db.create_token("BASE".into(), 0, "Base".into())
        .await
        .unwrap();
    db.create_token("ALT".into(), 0, "Alt".into())
        .await
        .unwrap();
    let secret_a =
        hex::decode("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
    let secret_b =
        hex::decode("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789").unwrap();
    let (address_a, _) = auth::sign_personal(&secret_a, "a").unwrap();
    let (address_b, _) = auth::sign_personal(&secret_b, "b").unwrap();
    let staff = db.insert_staff_member(venue::VN, "An", None).await.unwrap();
    let staff_b = db
        .insert_staff_member(venue::VN, "Binh", None)
        .await
        .unwrap();
    sqlx::query("UPDATE staff_members SET signing_address = $1 WHERE id = $2")
        .bind(&address_a)
        .bind(staff)
        .execute(&db.postgres)
        .await
        .unwrap();
    sqlx::query("UPDATE staff_members SET signing_address = $1 WHERE id = $2")
        .bind(&address_b)
        .bind(staff_b)
        .execute(&db.postgres)
        .await
        .unwrap();
    for role in [
        "kyc",
        "withdrawals",
        "market",
        "reconciliation",
        "compliance",
        "legal",
        "support",
    ] {
        grant(&db, staff, staff_b, role).await;
        grant(&db, staff_b, staff, role).await;
    }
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
    sqlx::query(
        "INSERT INTO tax_parameters (venue_id, withholding_bps, rounding, effective_at) VALUES ('vn', 10, 'up', $1)",
    )
    .bind(opened)
    .execute(&db.postgres)
    .await
    .unwrap();
    backend::custody::beneficiary::insert_fx_rate(&db, 25_000, 1, opened)
        .await
        .unwrap();
    for (base, reference) in [("BASE", "CV-BASE"), ("ALT", "CV-ALT")] {
        let market = db
            .create_market(
                base.into(),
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
        db.insert_listing_notice(&market.id, reference)
            .await
            .unwrap();
        db.set_market_status(&market.id, MarketStatus::Trading)
            .await
            .unwrap();
    }
    let base_treasury = install_chain(&db, "BASE", staff).await;
    let alt_treasury = install_chain(&db, "ALT", staff).await;
    let keys = kyc::keys().unwrap();
    for (purpose, number) in [
        ("client", "1100110011"),
        ("fee_tax", "2200220022"),
        ("house", "3300330033"),
    ] {
        fiat::insert_venue_bank_account(&db, &keys, purpose, number)
            .await
            .unwrap();
    }
    policy::enable_fiat(&db, staff).await.unwrap();
    let opening_before = opening_net(&db).await;

    // 1. Two staff sessions. A customer bearer is refused.
    let staff_session =
        day_login(&format!("{}/ops/session", server.ops_url), &secret_a, true).await;
    let staff_b_session =
        day_login(&format!("{}/ops/session", server.ops_url), &secret_b, true).await;
    let token_a = staff_session["token"].as_str().unwrap().to_string();
    let token_b = staff_b_session["token"].as_str().unwrap().to_string();
    let seller_secret = hex::decode("33".repeat(32)).unwrap();
    let buyer_secret = hex::decode("44".repeat(32)).unwrap();
    let seller_session = day_login(&server.url("/api/session"), &seller_secret, false).await;
    let buyer_session = day_login(&server.url("/api/session"), &buyer_secret, false).await;
    let seller_token = seller_session["token"].as_str().unwrap().to_string();
    let buyer_token = buyer_session["token"].as_str().unwrap().to_string();
    let seller_id = seller_session["account_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let buyer_id = buyer_session["account_id"]
        .as_str()
        .unwrap()
        .parse::<Uuid>()
        .unwrap();
    let (ops_status, _) = day_call(
        &format!("{}/ops/kyc/queue", server.ops_url),
        Some(&seller_token),
        None,
    )
    .await;
    assert_eq!(ops_status, 401);

    // 2. Dossier, then one KYC staff approves both sides of the later trade.
    let store = std::env::temp_dir().join(format!("exchange-kyc-day-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&store).unwrap();
    let jpeg = [0xFFu8, 0xD8, 0xFF, 0xD9];
    for (account_id, token, national_id, bank) in [
        (seller_id, &seller_token, "001234567890", "012345678901"),
        (buyer_id, &buyer_token, "001234567891", "012345678902"),
    ] {
        let mut documents = Vec::new();
        for kind in ["id_front", "id_back", "face"] {
            let stored = documents::store_document(&db, &keys, &store, account_id, kind, &jpeg)
                .await
                .unwrap();
            documents.push(stored.id);
        }
        let (status, body) = day_call(
            &server.url("/api/kyc/applications"),
            Some(token),
            Some(json!({
                "party_kind": "vn_individual",
                "full_name": "Nguyen Van A",
                "date_of_birth": "1990-01-31",
                "nationality": "VN",
                "address": "1 Le Loi, Ha Noi",
                "national_id": national_id,
                "phone": "+84912345678",
                "document_ids": documents,
            })),
        )
        .await;
        let submitted = day_ok(status, &body);
        db.insert_screening_result(&NewScreeningResult {
            application_id: submitted["application_id"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
            list_name: "test-list",
            list_version: "2026-12",
            outcome: "clear",
            decided_by: staff,
            notes: None,
        })
        .await
        .unwrap();
        let (status, body) = day_call(
            &format!("{}/ops/kyc/decide", server.ops_url),
            Some(&token_a),
            Some(json!({
                "account_id": account_id,
                "status": "approved",
                "reason": "ho so day",
            })),
        )
        .await;
        day_ok(status, &body);
        let _ = bank;
    }

    // 3. Linked bank, matching statement, and a confirmed sim deposit. No opening credit.
    for (token, account_id, number, amount) in [
        (&seller_token, seller_id, "012345678901", 200_000i128),
        (&buyer_token, buyer_id, "012345678902", 500_000i128),
    ] {
        let (status, body) = day_call(
            &server.url("/api/fiat/bank-accounts"),
            Some(token),
            Some(json!({
                "account_number": number,
                "holder_name": "Nguyen Van A",
                "bank_code": "VCB",
            })),
        )
        .await;
        day_ok(status, &body);
        let (status, body) = day_call(&server.url("/api/fiat/reference"), Some(token), None).await;
        let code = day_ok(status, &body)["code"].as_str().unwrap().to_string();
        let imported = fiat::import_line(
            &db,
            &keys,
            "client",
            &StatementLine {
                bank_ref: format!("day-{account_id}"),
                amount,
                narrative: format!("nop {code}"),
                counterparty_account: Some(number.to_string()),
                counterparty_name: Some("Nguyen Van A".to_string()),
                reported_balance: None,
                outcome: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(imported.status, "credited");
    }
    credit_chain(&db, "BASE", &base_treasury, None, 1_000_000, 10).await;
    credit_chain(&db, "ALT", &alt_treasury, None, 1_000_000, 10).await;
    for (token, ticker, owner) in [
        (&seller_token, "BASE", seller_id),
        (&buyer_token, "ALT", buyer_id),
    ] {
        let (status, body) = day_call(
            &server.url("/api/deposits/address"),
            Some(token),
            Some(json!({ "token": ticker })),
        )
        .await;
        let address = day_ok(status, &body);
        credit_chain(
            &db,
            ticker,
            address["address"].as_str().unwrap(),
            address["memo"].as_str().map(str::to_string),
            20,
            30,
        )
        .await;
        let _ = owner;
    }
    assert_eq!(opening_net(&db).await, opening_before);

    // 4. Sell BASE/VND. One tax posting and one trade statement.
    let (status, body) = day_call(
        &server.url("/api/trade"),
        Some(&seller_token),
        Some(json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": "BASE/VND",
            "side": "sell",
            "order_type": "limit",
            "price": "10000",
            "size": "10",
        })),
    )
    .await;
    day_ok(status, &body);
    let (status, body) = day_call(
        &server.url("/api/trade"),
        Some(&buyer_token),
        Some(json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": "BASE/VND",
            "side": "buy",
            "order_type": "limit",
            "price": "10000",
            "size": "10",
        })),
    )
    .await;
    day_ok(status, &body);
    let tax_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_entries WHERE business_code = 'tax_withholding'",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    let statements: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM statement_lines")
        .fetch_one(&db.postgres)
        .await
        .unwrap();
    assert!(tax_rows >= 1);
    assert!(statements >= 1);

    // 5. VND withdrawal inside the travel-rule threshold. It does not need a second approver.
    let (status, body) = day_call(
        &server.url("/api/withdrawals"),
        Some(&seller_token),
        Some(json!({
            "command_id": Uuid::new_v4(),
            "token": "VND",
            "amount": "1000",
            "destination": "012345678901",
            "purpose": "rut trong han muc",
            "beneficiary": {
                "full_name": "Nguyen Van A",
                "address": "1 Le Loi, Ha Noi",
                "account_number": "012345678901",
            },
        })),
    )
    .await;
    assert_eq!(day_ok(status, &body)["status"], "approved");

    // 6. Sweep collected fee and tax. The seller's available balance stays put.
    let available_before = db.get_balance(seller_id, "VND").await.unwrap().available;
    for kind in ["fee", "tax"] {
        let account = if kind == "fee" { "fee" } else { "tax" };
        let collected: String = sqlx::query_scalar(
            "SELECT COALESCE(SUM(credit - debit), 0)::text FROM ledger_entries WHERE venue_id = 'vn' AND account = $1::ledger_account AND token_ticker = 'VND'",
        )
        .bind(account)
        .fetch_one(&db.postgres)
        .await
        .unwrap();
        let amount: u128 = collected.parse().unwrap();
        assert!(amount > 0, "{kind} collected {amount}");
        let sweep = json!({ "kind": kind, "amount": amount.to_string() });
        let (status, body) = day_call(
            &format!("{}/ops/sweeps", server.ops_url),
            Some(&token_a),
            Some(sweep.clone()),
        )
        .await;
        assert_eq!(status, 409, "{body}");
        assert_eq!(body["code"], "APPROVAL_NEEDS_SECOND");
        let (status, body) = day_call(
            &format!("{}/ops/sweeps", server.ops_url),
            Some(&token_b),
            Some(sweep),
        )
        .await;
        assert_eq!(day_ok(status, &body)["status"], "awaiting_bank");
        let reference = body["reference"].as_str().unwrap_or_default().to_string();
        let reference: String = if reference.is_empty() {
            sqlx::query_scalar("SELECT reference FROM sweep_requests WHERE id = $1")
                .bind(body["id"].as_str().unwrap().parse::<Uuid>().unwrap())
                .fetch_one(&db.postgres)
                .await
                .unwrap()
        } else {
            reference
        };
        for (purpose, signed) in [
            ("client", format!("-{amount}")),
            ("fee_tax", amount.to_string()),
        ] {
            let bank: Uuid = sqlx::query_scalar(
                "SELECT id FROM venue_bank_accounts WHERE venue_id = 'vn' AND purpose = $1::bank_purpose",
            )
            .bind(purpose)
            .fetch_one(&db.postgres)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO bank_statement_lines (venue_bank_account_id, bank_ref, amount, narrative, status)
                 VALUES ($1, $2, $3::numeric, $4, 'imported')",
            )
            .bind(bank)
            .bind(format!("{kind}-{purpose}"))
            .bind(signed)
            .bind(&reference)
            .execute(&db.postgres)
            .await
            .unwrap();
        }
    }
    assert!(!ops::post_ready(&db).await.unwrap().is_empty());
    assert_eq!(
        db.get_balance(seller_id, "VND").await.unwrap().available,
        available_before
    );

    // 7. Halt one market, then the other market staff cancels the resting order.
    let before_order = db.get_balance(seller_id, "VND").await.unwrap();
    let (status, body) = day_call(
        &server.url("/api/trade"),
        Some(&seller_token),
        Some(json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": "BASE/VND",
            "side": "buy",
            "order_type": "limit",
            "price": "1000",
            "size": "1",
        })),
    )
    .await;
    day_ok(status, &body);
    assert!(db.get_balance(seller_id, "VND").await.unwrap().locked > before_order.locked);
    let (status, body) = day_call(
        &format!("{}/ops/markets/status", server.ops_url),
        Some(&token_a),
        Some(json!({ "market_id": "BASE/VND", "status": "halt", "reason": "ngat thi truong" })),
    )
    .await;
    day_ok(status, &body);
    let cancel = json!({ "market_id": "BASE/VND" });
    let (status, body) = day_call(
        &format!("{}/ops/markets/cancel-open", server.ops_url),
        Some(&token_a),
        Some(cancel.clone()),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "APPROVAL_NEEDS_SECOND");
    let (status, body) = day_call(
        &format!("{}/ops/markets/cancel-open", server.ops_url),
        Some(&token_b),
        Some(cancel),
    )
    .await;
    assert!(day_ok(status, &body)["cancelled"].as_u64().unwrap() >= 1);
    let after = db.get_balance(seller_id, "VND").await.unwrap();
    assert_eq!(after.locked, before_order.locked);
    assert_eq!(after.available, before_order.available);

    // 8. Restricted close-only account sells ALT and cannot buy.
    let (status, body) = day_call(
        &format!("{}/ops/kyc/decide", server.ops_url),
        Some(&token_a),
        Some(json!({ "account_id": buyer_id, "status": "restricted", "reason": "dong vi the" })),
    )
    .await;
    day_ok(status, &body);
    let (status, body) = day_call(
        &format!("{}/ops/accounts/close-only", server.ops_url),
        Some(&token_a),
        Some(json!({ "account_id": buyer_id, "enabled": true })),
    )
    .await;
    day_ok(status, &body);
    let (status, body) = day_call(
        &server.url("/api/trade"),
        Some(&seller_token),
        Some(json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": "ALT/VND",
            "side": "buy",
            "order_type": "limit",
            "price": "1000",
            "size": "1",
        })),
    )
    .await;
    day_ok(status, &body);
    let (status, body) = day_call(
        &server.url("/api/trade"),
        Some(&buyer_token),
        Some(json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": "ALT/VND",
            "side": "sell",
            "order_type": "limit",
            "price": "1000",
            "size": "1",
        })),
    )
    .await;
    day_ok(status, &body);
    let lines_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries")
        .fetch_one(&db.postgres)
        .await
        .unwrap();
    let (status, body) = day_call(
        &server.url("/api/trade"),
        Some(&buyer_token),
        Some(json!({
            "type": "place_order",
            "command_id": Uuid::new_v4(),
            "market_id": "ALT/VND",
            "side": "buy",
            "order_type": "limit",
            "price": "1000",
            "size": "1",
        })),
    )
    .await;
    assert_eq!(body["code"], "ORDER_NOT_CLOSING", "{status} {body}");
    let lines_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries")
        .fetch_one(&db.postgres)
        .await
        .unwrap();
    assert_eq!(lines_after, lines_before);

    // 9. The shared address of the two customers is one alert. Compliance closes it.
    let books = backend::api::book_cache::BookCache::default();
    assert!(ops::scan(&db, &books).await.unwrap() >= 1);
    let alert: Uuid = sqlx::query_scalar(
        "SELECT id FROM surveillance_alerts WHERE venue_id = 'vn' ORDER BY created_at LIMIT 1",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    let (status, body) = day_call(
        &format!("{}/ops/surveillance/disposition", server.ops_url),
        Some(&token_a),
        Some(json!({ "alert_id": alert, "outcome": "not_suspicious", "note": "da xem xet" })),
    )
    .await;
    day_ok(status, &body);
    let (status, body) = day_call(&server.url("/api/disclosures"), Some(&seller_token), None).await;
    let public = day_ok(status, &body).to_string();
    assert!(!public.contains("wash"));
    assert!(!public.contains("cancel_burst"));

    // 10. S2 on the halted market, a disclosure inside 24 hours, then the other staff resumes it.
    let (status, body) = day_call(
        &format!("{}/ops/incidents", server.ops_url),
        Some(&token_a),
        Some(json!({
            "market_id": "BASE/VND",
            "level": "S2",
            "customer_impact": true,
            "reason": "ngat de xu ly",
        })),
    )
    .await;
    let incident = day_ok(status, &body)["id"].as_str().unwrap().to_string();
    let (status, body) = day_call(
        &format!("{}/ops/markets/status", server.ops_url),
        Some(&token_b),
        Some(json!({ "market_id": "BASE/VND", "status": "trading", "reason": "mo lai som" })),
    )
    .await;
    assert_eq!(body["code"], "DISCLOSURE_LATE", "{status} {body}");
    let disclosure = json!({
        "kind": "incident",
        "title": "Su co thi truong",
        "body": "Da ngat va mo lai sau cong bo.",
        "incident_id": incident,
    });
    let (status, body) = day_call(
        &format!("{}/ops/disclosures", server.ops_url),
        Some(&token_a),
        Some(disclosure.clone()),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "APPROVAL_NEEDS_SECOND");
    let (status, body) = day_call(
        &format!("{}/ops/disclosures", server.ops_url),
        Some(&token_b),
        Some(disclosure),
    )
    .await;
    day_ok(status, &body);
    let (status, body) = day_call(
        &format!("{}/ops/markets/status", server.ops_url),
        Some(&token_b),
        Some(json!({ "market_id": "BASE/VND", "status": "trading", "reason": "mo lai" })),
    )
    .await;
    day_ok(status, &body);
    let trading: String =
        sqlx::query_scalar("SELECT status::text FROM markets WHERE id = 'BASE/VND'")
            .fetch_one(&db.postgres)
            .await
            .unwrap();
    assert_eq!(trading, "trading");
    for code in [
        "risk",
        "issuance",
        "custody",
        "trading",
        "house",
        "aml",
        "disclosure",
        "control",
        "surveillance",
        "complaints",
    ] {
        let bytes = ops::read_procedure(code).unwrap();
        sqlx::query("SELECT procedure_insert('vn', $1, $2, 'in_dossier', NULL, $3, $4)")
            .bind(code)
            .bind(ops::sha256(&bytes).as_slice())
            .bind(staff)
            .bind(staff_b)
            .execute(&db.postgres)
            .await
            .unwrap();
    }
    ops::procedures_check(&db).await.unwrap();
    let dossier: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM procedure_versions WHERE venue_id = 'vn' AND status = 'in_dossier'",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    assert_eq!(dossier, 10);

    // 11. Monthly report matches the sums. Ten retention files each have a row. Opening did not move.
    let month = Utc::now()
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap())
        .format("%Y-%m")
        .to_string();
    let out = std::env::temp_dir().join(format!("day1-{}", Uuid::new_v4()));
    let report = ops::regulatory_report(&db, &month, &out).await.unwrap();
    let quote: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(quote_amount), 0)::text FROM trades WHERE market_id = 'BASE/VND'",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    let fee: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(buyer_fee + seller_fee), 0)::text FROM trades WHERE market_id = 'BASE/VND'",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    let tax: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(tax_amount), 0)::text FROM trades WHERE market_id = 'BASE/VND'",
    )
    .fetch_one(&db.postgres)
    .await
    .unwrap();
    let row = report["markets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["market_id"] == "BASE/VND")
        .unwrap();
    assert_eq!(row["quote_amount"], quote);
    assert_eq!(row["fees"][0]["amount"], fee);
    assert_eq!(row["tax_amount"], tax);
    assert_eq!(report["issuance"].as_array().unwrap().len(), 0);
    assert!(
        report["approved_in_month"]
            .as_str()
            .unwrap()
            .parse::<i64>()
            .unwrap()
            >= 2
    );
    let text = report.to_string();
    assert!(!text.contains("001234567890"));
    assert!(!text.contains("001234567891"));
    let retention = out.join("retention");
    let manifest = ops::retention_export(
        &db,
        Utc::now() - Duration::days(1),
        Utc::now() + Duration::hours(1),
        &retention,
    )
    .await
    .unwrap();
    for file in manifest["files"].as_array().unwrap() {
        assert!(file["lines"].as_u64().unwrap() >= 1, "{file}");
    }
    assert_eq!(opening_net(&db).await, opening_before);
    let codes: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT business_code FROM ledger_entries WHERE venue_id = 'vn'",
    )
    .fetch_all(&db.postgres)
    .await
    .unwrap();
    let allowed = [
        "place",
        "cancel",
        "trade_quote",
        "trade_quote_surplus",
        "trade_quote_fee",
        "fee_vat",
        "tax_withholding",
        "deposit_seen",
        "deposit_credit",
        "treasury_credit",
        "fiat_seen",
        "fiat_credit",
        "withdrawal_lock",
        "fee_sweep",
        "tax_sweep",
    ];
    for code in &codes {
        assert!(
            allowed.contains(&code.as_str()),
            "unexpected business_code {code} in {codes:?}"
        );
    }
}
