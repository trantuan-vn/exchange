//! Spec 13 wave 3: book halt, cancel-open gate, market create on /ops.
//! `cargo test -p backend --features test-tools --test ops_wave3_tests`

use std::fs;
use std::path::PathBuf;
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
            std::env::temp_dir().join("exchange-kyc-ops-wave3"),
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
    market_id: String,
}

async fn world() -> World {
    ensure_vn_env();
    let server = TestServer::start().await.expect("server");
    let db = server.db().clone();
    db.create_token("VND".into(), 0, "Dong".into())
        .await
        .expect("vnd");
    db.create_token("BASE".into(), 8, "Base".into())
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

async fn two_code(world: &World, path: &str, body: Value) -> String {
    let (status, reply) = two(world, path, body).await;
    let _ = status;
    reply["code"].as_str().unwrap_or("").to_string()
}

#[tokio::test]
async fn book_halt_needs_two_market_and_resume_does_not_reopen_markets() {
    let world = world().await;
    let market = login(&world, &world.address_a, &world.secret_a).await;
    let halt = json!({
        "customer_impact": false,
        "reason": "ops wave 3 halt"
    });
    let (status, body) = post(&world, &market, "/ops/book/halt", halt.clone()).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "APPROVAL_NEEDS_SECOND");
    let (status, body) = post(&world, &market, "/ops/book/halt", halt.clone()).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], "SELF_APPROVAL");

    let peer = login(&world, &world.address_b, &world.secret_b).await;
    let (status, body) = post(&world, &peer, "/ops/book/halt", halt).await;
    assert_eq!(status, 200, "{body}");

    let (status, listed) = get(&world, &market, "/ops/markets").await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["trading_halted"], true);
    let row = listed["markets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == world.market_id)
        .expect("market");
    assert_eq!(row["status"], "halt");

    sqlx::query(
        "INSERT INTO staff_role_events (staff_id, role, action, actor_a, actor_b) VALUES ($1, 'market', 'grant', $2, $3)",
    )
    .bind(world.staff_c)
    .bind(world.staff)
    .bind(world.staff_b)
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let market_only = login(&world, &world.address_c, &world.secret_c).await;
    let (status, body) = post(&world, &market, "/ops/book/resume", json!({})).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "APPROVAL_NEEDS_SECOND");
    let (status, body) = post(&world, &market_only, "/ops/book/resume", json!({})).await;
    assert_ne!(status, 200, "{body}");

    let recon = login(&world, &world.address_b, &world.secret_b).await;
    let (status, body) = post(&world, &recon, "/ops/book/resume", json!({})).await;
    assert_eq!(status, 200, "{body}");

    let (status, listed) = get(&world, &market, "/ops/markets").await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["trading_halted"], false);
    let row = listed["markets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == world.market_id)
        .expect("market");
    assert_eq!(row["status"], "halt");
}

#[tokio::test]
async fn cancel_open_while_trading_is_market_not_halted() {
    let world = world().await;
    let market = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = post(
        &world,
        &market,
        "/ops/markets/cancel-open",
        json!({ "market_id": world.market_id, "actor_b": world.staff_b }),
    )
    .await;
    assert_ne!(status, 200, "{body}");
    assert_eq!(body["code"], "MARKET_NOT_HALTED");
}

#[tokio::test]
async fn create_market_goes_through_ops_and_detail_accepts_slash_id() {
    let world = world().await;
    let legal = login(&world, &world.address_a, &world.secret_a).await;
    let (status, body) = two(
        &world,
        "/ops/assets",
        json!({
            "ticker": "NEWC",
            "decimals": 8,
            "name": "New Coin",
            "reason": "list token"
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (status, body) = two(
        &world,
        "/ops/markets",
        json!({
            "base": "NEWC",
            "quote": "VND",
            "tick_size": "1",
            "lot_size": "1",
            "min_size": "1",
            "investor_scope": "any_verified",
            "reason": "list market"
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["id"], "NEWC/VND");

    let market = login(&world, &world.address_b, &world.secret_b).await;
    let (status, detail) = get(&world, &market, "/ops/markets/NEWC/VND").await;
    assert_eq!(status, 200, "{detail}");
    assert_eq!(detail["id"], "NEWC/VND");
    assert_eq!(detail["status"], "pending_notice");
    assert!(
        detail["param_history"].as_array().unwrap().len() >= 1,
        "{detail}"
    );
    assert!(detail["circuit_history"].as_array().is_some(), "{detail}");
    assert!(detail["risk_history"].as_array().is_some(), "{detail}");

    let (status, fees) = get(&world, &market, "/ops/fees").await;
    assert_eq!(status, 200, "{fees}");
    assert!(fees["schedules"].as_array().unwrap().len() >= 1, "{fees}");

    let admin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../frontend_admin/src");
    let mut hits = Vec::new();
    fn walk(dir: &PathBuf, hits: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, hits);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("ts")
                || path.extension().and_then(|ext| ext.to_str()) == Some("tsx")
            {
                let text = fs::read_to_string(&path).unwrap();
                if text.contains("/api/admin") {
                    hits.push(path.display().to_string());
                }
            }
        }
    }
    walk(&admin, &mut hits);
    assert!(hits.is_empty(), "{hits:?}");
}

#[tokio::test]
async fn staff_can_open_chain_custody_from_ops() {
    let world = world().await;
    let market = login(&world, &world.address_a, &world.secret_a).await;
    let recon = login(&world, &world.address_b, &world.secret_b).await;

    let (status, body) = two(
        &world,
        "/ops/assets/policies",
        json!({
            "token": "BASE",
            "confirmations_credit": 3,
            "confirmations_final": 6,
            "dust_atoms": "0",
            "min_withdrawal_atoms": "1",
            "gas_atoms": "10",
            "hot_per_tx": "1000000",
            "hot_daily": "3000000",
            "warm_per_tx": "10000000",
            "warm_daily": "20000000",
            "account_per_tx": "1000000000",
            "account_daily": "1000000000",
            "address_pattern": "^sim1[0-9a-f]{32}$",
            "opening": true,
            "reason": "open base custody"
        }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (status, setup) = get(&world, &market, "/ops/assets/BASE/custody").await;
    assert_eq!(status, 200, "{setup}");
    assert_eq!(setup["ready"], false);
    assert!(setup["missing"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item == "sources"));

    for name in ["alpha", "beta"] {
        let (status, body) = two(
            &world,
            "/ops/assets/sources",
            json!({
                "token": "BASE",
                "name": name,
                "reason": "add source"
            }),
        )
        .await;
        assert_eq!(status, 200, "{body}");
    }

    for (tier, address) in [
        ("hot", "sim1aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        ("cold", "sim1bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
        ("treasury", "sim1cccccccccccccccccccccccccccccccc"),
    ] {
        let (status, body) = two(
            &world,
            "/ops/assets/addresses",
            json!({
                "token": "BASE",
                "tier": tier,
                "address": address,
                "reason": "add operating address"
            }),
        )
        .await;
        assert_eq!(status, 200, "{body}");
    }

    let (status, setup) = get(&world, &market, "/ops/assets/BASE/custody").await;
    assert_eq!(status, 200, "{setup}");
    assert_eq!(setup["ready"], true, "{setup}");
    assert_eq!(setup["halted"], false, "{setup}");

    let (status, body) = post(
        &world,
        &recon,
        "/ops/assets/custody",
        json!({ "token": "BASE", "reason": "enable base custody" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (status, listed) = get(&world, &market, "/ops/assets").await;
    assert_eq!(status, 200, "{listed}");
    let row = listed["assets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["ticker"] == "BASE")
        .expect("BASE");
    assert_eq!(row["credits_enabled"], true);
    assert_eq!(row["withdrawals_enabled"], true);

    let support = login(&world, &world.address_c, &world.secret_c).await;
    let (status, body) = get(&world, &support, "/ops/assets/BASE/custody").await;
    assert_eq!(status, 403, "{body}");
}

#[tokio::test]
async fn staff_declare_a_real_chain_from_ops() {
    let world = world().await;
    let market = login(&world, &world.address_a, &world.secret_a).await;
    let recon = login(&world, &world.address_b, &world.secret_b).await;
    let policy = |token: &str, pattern: &str| {
        json!({
            "token": token,
            "confirmations_credit": 3,
            "confirmations_final": 6,
            "dust_atoms": "0",
            "min_withdrawal_atoms": "10000",
            "gas_atoms": "2000",
            "hot_per_tx": "1000000",
            "hot_daily": "3000000",
            "warm_per_tx": "10000000",
            "warm_daily": "20000000",
            "account_per_tx": "1000000000",
            "account_daily": "1000000000",
            "address_pattern": pattern,
            "opening": true,
            "reason": "declare chain"
        })
    };
    let missing = |setup: &Value, what: &str| {
        setup["missing"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item == what)
    };

    // A family without an adapter is stored and cannot open.
    world
        .db
        .create_token("ELSE".into(), 9, "Else".into())
        .await
        .unwrap();
    let mut other = policy("ELSE", "^.+$");
    other["network"] = json!("other");
    other["network_id"] = json!("solana-devnet");
    let (status, body) = two(&world, "/ops/assets/policies", other).await;
    assert_eq!(status, 200, "{body}");
    let (_, setup) = get(&world, &market, "/ops/assets/ELSE/custody").await;
    assert!(missing(&setup, "adapter"), "{setup}");
    let (_, body) = post(
        &world,
        &recon,
        "/ops/assets/custody",
        json!({ "token": "ELSE", "reason": "enable" }),
    )
    .await;
    assert_eq!(body["code"], "CUSTODY_INCOMPLETE", "{body}");

    // The same request the admin form sends.
    let pattern = "^(bcrt1[02-9ac-hj-np-z]{39,59}|[mn2][1-9A-HJ-NP-Za-km-z]{25,34})$";
    let mut declared = policy("BASE", pattern);
    declared["network"] = json!("bitcoin");
    declared["network_id"] = json!("bitcoin-regtest");
    declared["contract"] = Value::Null;
    declared["requires_memo"] = json!(true);
    declared["recon_tolerance_atoms"] = json!("20000");
    let mut wrong = declared.clone();
    wrong["address_pattern"] = json!("^sim1[0-9a-f]{32}$");
    let (_, body) = post(&world, &market, "/ops/assets/policies", wrong).await;
    assert_eq!(body["code"], "INVALID_PARAMETER", "{body}");
    let (status, body) = two(&world, "/ops/assets/policies", declared).await;
    assert_eq!(status, 200, "{body}");

    let (status, setup) = get(&world, &market, "/ops/assets/BASE/custody").await;
    assert_eq!(status, 200, "{setup}");
    assert_eq!(setup["network"], "bitcoin");
    assert_eq!(setup["network_id"], "bitcoin-regtest");
    assert_eq!(setup["settings"]["recon_tolerance_atoms"], "20000");
    assert!(missing(&setup, "cluster_key"), "{setup}");

    let generator =
        hex::decode("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798").unwrap();
    backend::custody::adapter::keys::publish(&world.db, &generator)
        .await
        .unwrap();

    let source = |name: &str, url: Option<&str>| json!({ "token": "BASE", "name": name, "rpc_url": url, "reason": "add source" });
    let alpha = "http://user:hidden@node-a:18443";
    assert_eq!(
        two_code(&world, "/ops/assets/sources", source("alpha", None)).await,
        "INVALID_PARAMETER"
    );
    let (status, body) = two(&world, "/ops/assets/sources", source("alpha", Some(alpha))).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        two_code(&world, "/ops/assets/sources", source("beta", Some(alpha))).await,
        "COMMAND_CONFLICT"
    );
    let (status, body) = two(
        &world,
        "/ops/assets/sources",
        source("beta", Some("http://node-b:18443")),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    let (_, setup) = get(&world, &market, "/ops/assets/BASE/custody").await;
    assert_eq!(setup["sources"][0]["rpc_url"], "http://node-a:18443");
    let offered = |tier: &str| {
        setup["cluster_addresses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["tier"] == tier)
            .and_then(|row| row["address"].as_str())
            .expect("cluster address")
            .to_string()
    };
    let address = |tier: &str, value: &str| json!({ "token": "BASE", "tier": tier, "address": value, "reason": "add address" });
    let (_, body) = post(
        &world,
        &market,
        "/ops/assets/addresses",
        address("hot", &offered("cold")),
    )
    .await;
    assert_eq!(body["code"], "ADDRESS_INVALID", "{body}");
    for tier in ["hot", "cold", "treasury"] {
        let value = offered(tier);
        assert!(value.starts_with("bcrt1p"), "{value}");
        let (status, body) = two(&world, "/ops/assets/addresses", address(tier, &value)).await;
        assert_eq!(status, 200, "{body}");
    }
    let (_, setup) = get(&world, &market, "/ops/assets/BASE/custody").await;
    assert_eq!(setup["ready"], true, "{setup}");
    let (status, body) = post(
        &world,
        &recon,
        "/ops/assets/custody",
        json!({ "token": "BASE", "reason": "enable" }),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    // A later row that leaves the declaration out keeps it.
    let mut later = policy("BASE", pattern);
    later["opening"] = json!(false);
    let (status, body) = two(&world, "/ops/assets/policies", later).await;
    assert_eq!(status, 200, "{body}");
    let (_, setup) = get(&world, &market, "/ops/assets/BASE/custody").await;
    assert_eq!(setup["network_id"], "bitcoin-regtest", "{setup}");
    assert_eq!(setup["requires_memo"], true, "{setup}");
    assert_eq!(setup["settings"]["recon_tolerance_atoms"], "20000");
}

#[tokio::test]
async fn draft_token_and_market_can_be_edited_and_removed() {
    let world = world().await;
    let legal = login(&world, &world.address_a, &world.secret_a).await;
    let support = login(&world, &world.address_c, &world.secret_c).await;
    let pair = |mut body: Value| {
        body["reason"] = json!("fix a typo");
        body
    };
    for ticker in ["TYPO", "OTHER"] {
        let body = pair(json!({ "ticker": ticker, "decimals": 6, "name": "Draft" }));
        let (status, body) = two(&world, "/ops/assets", body).await;
        assert_eq!(status, 200, "{body}");
    }
    let body = pair(json!({
        "base": "TYPO", "quote": "VND", "tick_size": "1", "lot_size": "1", "min_size": "1"
    }));
    let (status, body) = two(&world, "/ops/markets", body).await;
    assert_eq!(status, 200, "{body}");
    sqlx::query(
        "INSERT INTO circuit_breakers (market_id, band_bps, window_seconds, effective_at, created_by)
         VALUES ('TYPO/VND', 500, 60, NOW(), $1)",
    )
    .bind(world.staff)
    .execute(&world.db.postgres)
    .await
    .unwrap();

    let (status, draft) = get(&world, &legal, "/ops/assets/TYPO/draft").await;
    assert_eq!(status, 200, "{draft}");
    assert_eq!(draft["blocker"], Value::Null);
    assert_eq!(draft["markets"], json!(["TYPO/VND"]));

    let edit =
        pair(json!({ "ticker": "TYPO", "new_ticker": "FIXED", "decimals": 18, "name": "Fixed" }));
    let (status, body) = post(&world, &support, "/ops/assets/edit", edit.clone()).await;
    assert_eq!(status, 403, "{body}");
    let taken =
        pair(json!({ "ticker": "OTHER", "new_ticker": "TYPO", "decimals": 6, "name": "Draft" }));
    assert_eq!(
        two_code(&world, "/ops/assets/edit", taken).await,
        "ASSET_EXISTS"
    );
    let (status, body) = post(&world, &legal, "/ops/assets/edit", edit.clone()).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["code"], "APPROVAL_NEEDS_SECOND");
    let (_, body) = post(&world, &legal, "/ops/assets/edit", edit.clone()).await;
    assert_eq!(body["code"], "SELF_APPROVAL");
    let peer = login(&world, &world.address_b, &world.secret_b).await;
    let (status, body) = post(&world, &peer, "/ops/assets/edit", edit).await;
    assert_eq!(status, 200, "{body}");
    assert!(world.db.get_token("TYPO").await.is_err());
    assert_eq!(world.db.get_token("FIXED").await.unwrap().decimals, 18);
    assert!(world
        .db
        .catalog_staff_managed("token", "TYPO")
        .await
        .unwrap());
    assert!(world
        .db
        .catalog_staff_managed("market", "TYPO/VND")
        .await
        .unwrap());
    assert!(!world
        .db
        .catalog_staff_managed("token", "OTHER")
        .await
        .unwrap());

    let (_, detail) = get(&world, &legal, "/ops/markets/FIXED/VND").await;
    assert_eq!(detail["draft_blocker"], Value::Null, "{detail}");
    assert_eq!(detail["circuit"]["band_bps"], 500, "{detail}");

    let body = pair(json!({
        "market_id": "FIXED/VND", "base": "OTHER", "tick_size": "10",
        "lot_size": "1000000000000000", "min_size": "2000000000000000",
        "investor_scope": "foreign_only"
    }));
    let (status, body) = two(&world, "/ops/markets/edit", body).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["id"], "OTHER/VND");
    let (_, detail) = get(&world, &legal, "/ops/markets/OTHER/VND").await;
    assert_eq!(detail["tick_size"], "10");
    assert_eq!(detail["lot_size"], "1000000000000000");
    assert_eq!(detail["investor_scope"], "foreign_only");
    assert_eq!(detail["circuit"]["band_bps"], 500);

    let body = pair(json!({ "market_id": "OTHER/VND" }));
    let (status, body) = two(&world, "/ops/markets/remove", body).await;
    assert_eq!(status, 200, "{body}");
    assert!(world.db.get_market("OTHER/VND").await.is_err());

    let body = pair(json!({
        "base": "FIXED", "quote": "VND", "tick_size": "1", "lot_size": "1", "min_size": "1"
    }));
    let (status, body) = two(&world, "/ops/markets", body).await;
    assert_eq!(status, 200, "{body}");
    let body = pair(json!({ "ticker": "FIXED" }));
    let (status, body) = two(&world, "/ops/assets/remove", body).await;
    assert_eq!(status, 200, "{body}");
    assert!(world.db.get_token("FIXED").await.is_err());
    assert!(world.db.get_market("FIXED/VND").await.is_err());

    // Opened, quoted, noticed and configured entries stay.
    for ticker in ["BASE", "VND"] {
        let (_, draft) = get(&world, &legal, &format!("/ops/assets/{ticker}/draft")).await;
        assert!(draft["blocker"].is_string(), "{draft}");
        let body = pair(json!({ "ticker": ticker }));
        let (status, body) = two(&world, "/ops/assets/remove", body).await;
        assert_eq!(status, 409, "{body}");
        assert_eq!(body["code"], "ASSET_IN_USE");
    }
    let body = pair(json!({
        "base": "OTHER", "quote": "VND", "tick_size": "1", "lot_size": "1", "min_size": "1"
    }));
    let (status, body) = two(&world, "/ops/markets", body).await;
    assert_eq!(status, 200, "{body}");
    world
        .db
        .insert_listing_notice("OTHER/VND", "CV-OTHER")
        .await
        .unwrap();
    for market in [world.market_id.as_str(), "OTHER/VND"] {
        let body = pair(json!({ "market_id": market }));
        let (status, body) = two(&world, "/ops/markets/remove", body).await;
        assert_eq!(status, 409, "{body}");
        assert_eq!(body["code"], "MARKET_IN_USE");
    }
    world
        .db
        .create_token("HELD".into(), 8, "Held".into())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO asset_controls (venue_id, token_ticker, withdrawals_enabled, credits_enabled)
         VALUES ('vn', 'HELD', FALSE, FALSE)",
    )
    .execute(&world.db.postgres)
    .await
    .unwrap();
    let body =
        pair(json!({ "ticker": "HELD", "new_ticker": "HELD", "decimals": 6, "name": "Held" }));
    assert_eq!(
        two_code(&world, "/ops/assets/edit", body).await,
        "ASSET_IN_USE"
    );
}
