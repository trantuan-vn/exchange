//! Phase C closing gates on venue `vn` (spec 03-giai-doan-c.md section 17). Requires Docker for TestDb.
//! Run with: `cargo test -p backend --features test-tools,hot-signer --test phase_c_tests`
//!
//! The sim chain and the scripted bank feed write what the sources and the bank report; the
//! tests then run the same `custody::tick` and `fiat` import that `custodyd` and `fiatd` run.
//! Signing tests need `hot-signer` as well. Like phase B, this binary only runs as `vn`.
#![cfg(feature = "test-tools")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Once;

use backend::custody::addresses;
use backend::custody::beneficiary::{insert_fx_rate, insert_price_mark};
use backend::custody::policy::{self, NewAssetPolicy};
use backend::custody::recon::ChainRecon;
use backend::custody::sim::{self, SimChain, SimObservation};
use backend::custody::withdrawals;
use backend::db::fees::NewFeeSchedule;
use backend::db::kyc::NewScreeningResult;
use backend::db::Db;
use backend::engine::command::invariant_rows;
use backend::errors::ExchangeError;
use backend::fiat::{self, StatementLine};
use backend::kyc::{self, applications, documents, PiiKeys};
use backend::models::api::{KycApplicationRequest, KycBeneficialOwner, KycIdKind};
use backend::models::domain::{
    Account, AccountStatus, InvestorScope, Market, MarketStatus, PartyKind, Side,
};
use backend::venue;
use chrono::{Duration, Utc};
use exchange_test_utils::{helpers, TestServer};
use serde_json::{json, Value};
use uuid::Uuid;

const VND: &str = "VND";
const BASE: &str = "BASE";
const MEMO: &str = "MEMO";
const SOURCES: [&str; 2] = ["alpha", "beta"];
const USER_AGENT: &str = "phase-c-tests/1.0";
const LOCALHOST: &str = "127.0.0.1";
const JPEG: [u8; 4] = [0xFF, 0xD8, 0xFF, 0xD9];
const VN_INDIVIDUAL_DOCS: [&str; 3] = ["id_front", "id_back", "face"];
const FOREIGN_INDIVIDUAL_DOCS: [&str; 1] = ["passport"];
const ORGANIZATION_DOCS: [&str; 2] = ["registration", "resolution"];

const CREDIT_DEPTH: i32 = 3;
const FINAL_DEPTH: i32 = 6;
const DUST: u128 = 50;
const GAS: u128 = 10;
const HOT_PER_TX: u128 = 1_000_000;
const WARM_PER_TX: u128 = 10_000_000;
const TREASURY_FLOAT: u128 = 1_000_000;
const PRICE: u128 = 10_000;
const DEDICATED: &str = "9704000011112222";
const LINKED: &str = "0123456789";

// ============================================================================
// Environment and fixtures
// ============================================================================

static VN_ENV: Once = Once::new();

fn ensure_vn_env() {
    VN_ENV.call_once(|| {
        std::env::set_var("VENUE_ID", venue::VN);
        std::env::set_var("PII_KEY", "11".repeat(32));
        std::env::set_var("PII_HMAC_KEY", "22".repeat(32));
        std::env::set_var(
            "KYC_STORE",
            std::env::temp_dir().join("exchange-kyc-phase-c"),
        );
        std::env::remove_var("TRUST_PROXY");
    });
    assert_eq!(
        venue::id(),
        venue::VN,
        "venue was read before ensure_vn_env"
    );
}

struct TempStore(PathBuf);

impl TempStore {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("exchange-kyc-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create kyc store");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
struct Reply {
    status: u16,
    body: Value,
}

impl Reply {
    fn ok(&self) -> &Self {
        assert_eq!(self.status, 200, "{}", self.body);
        self
    }

    fn rejected(&self, status: u16, code: &str) -> &Self {
        assert_eq!(self.status, status, "{}", self.body);
        assert_eq!(self.body["code"], code, "{}", self.body);
        self
    }

    fn id(&self) -> Uuid {
        Uuid::parse_str(self.body["id"].as_str().expect("id")).expect("uuid")
    }
}

async fn grant_role(db: &Db, staff: Uuid, other: Uuid, role: &str) {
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
    .expect("grant role");
}

fn sim_address() -> String {
    format!("sim1{}", Uuid::new_v4().simple())
}

fn block(height: i32) -> String {
    format!("b{height}")
}

/// A `vn` server with `VND`(0), `BASE`(0) under a sim-chain policy (credit 3, final 6, two
/// sources), two staff, the phase B fee and tax setup, `BASE/VND` trading, and the treasury
/// funded so the venue can pay network fees.
struct Vn {
    server: TestServer,
    client: reqwest::Client,
    keys: PiiKeys,
    store: TempStore,
    staff: Uuid,
    staff_b: Uuid,
    market: Market,
    tip: AtomicI32,
    hot: String,
    cold: String,
    treasury: String,
}

fn base_policy(token: &str, staff: Uuid, requires_memo: bool) -> NewAssetPolicy {
    let opened = Utc::now() - Duration::hours(1);
    NewAssetPolicy {
        token_ticker: token.to_string(),
        confirmations_credit: CREDIT_DEPTH,
        confirmations_final: FINAL_DEPTH,
        dust_atoms: DUST,
        min_withdrawal_atoms: 1,
        gas_atoms: GAS,
        hot_per_tx: HOT_PER_TX,
        hot_daily: 3 * HOT_PER_TX,
        warm_per_tx: WARM_PER_TX,
        warm_daily: 2 * WARM_PER_TX,
        account_per_tx: 1_000_000_000_000,
        account_daily: 1_000_000_000_000,
        recon_tolerance_atoms: 0,
        recon_max_age_seconds: 3600,
        requires_memo,
        address_pattern: "^sim1[0-9a-f]{32}$".to_string(),
        min_sources: 2,
        announced_at: opened,
        effective_at: opened,
        opening: true,
        created_by: staff,
        network: "sim".to_string(),
        network_id: "sim".to_string(),
        contract: None,
    }
}

/// Policy, two sources, operating addresses and `enable_custody` for one chain asset.
async fn chain_asset(
    db: &Db,
    token: &str,
    staff: Uuid,
    requires_memo: bool,
) -> (String, String, String) {
    policy::insert_asset_policy(db, &base_policy(token, staff, requires_memo))
        .await
        .expect("policy");
    for source in SOURCES {
        policy::insert_chain_source(db, token, source)
            .await
            .expect("source");
    }
    let hot = sim_address();
    let cold = sim_address();
    let treasury = sim_address();
    policy::insert_operating_address(db, token, "hot", &hot)
        .await
        .expect("hot");
    policy::insert_operating_address(db, token, "cold", &cold)
        .await
        .expect("cold");
    policy::insert_operating_address(db, token, "treasury", &treasury)
        .await
        .expect("treasury");
    policy::enable_custody(db, token, staff)
        .await
        .expect("enable custody");
    (hot, cold, treasury)
}

async fn setup_vn() -> Vn {
    ensure_vn_env();
    let server = TestServer::start().await.expect("server");
    let db = server.db().clone();
    db.create_token(VND.to_string(), 0, "Vietnamese Dong".to_string())
        .await
        .expect("VND");
    db.create_token(BASE.to_string(), 0, "Base Token".to_string())
        .await
        .expect("BASE");
    let staff = db
        .insert_staff_member(venue::VN, "Phase C reviewer", None)
        .await
        .expect("staff");
    let staff_b = db
        .insert_staff_member(venue::VN, "Phase C second reviewer", None)
        .await
        .expect("staff b");

    let opened = Utc::now() - Duration::hours(1);
    db.insert_fee_schedule(&NewFeeSchedule {
        venue_id: venue::VN.to_string(),
        market_id: None,
        maker_fee_bps: 10,
        taker_fee_bps: 10,
        vat_bps: 0,
        announced_at: opened,
        effective_at: opened,
        opening: true,
        created_by: staff,
    })
    .await
    .expect("opening schedule");
    sqlx::query(
        "INSERT INTO tax_parameters (venue_id, withholding_bps, rounding, effective_at) VALUES ('vn', 10, 'up', $1)",
    )
    .bind(Utc::now() - Duration::days(1))
    .execute(&db.postgres)
    .await
    .expect("tax parameter");
    let market = db
        .create_market(
            BASE.to_string(),
            VND.to_string(),
            1,
            1,
            1,
            50,
            50,
            500,
            Some(InvestorScope::AnyVerified),
        )
        .await
        .expect("market");
    db.insert_listing_notice(&market.id, &format!("CV-{}", market.id))
        .await
        .expect("notice");
    let market = db
        .set_market_status(&market.id, MarketStatus::Trading)
        .await
        .expect("trading");

    let (hot, cold, treasury) = chain_asset(&db, BASE, staff, false).await;
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .build()
        .expect("client");
    let vn = Vn {
        server,
        client,
        keys: kyc::keys().expect("pii keys"),
        store: TempStore::new(),
        staff,
        staff_b,
        market,
        tip: AtomicI32::new(9),
        hot,
        cold,
        treasury,
    };
    let treasury = vn.treasury.clone();
    let (_, height) = vn.deposit_to(BASE, &treasury, TREASURY_FLOAT, None).await;
    vn.advance_to(height + CREDIT_DEPTH - 1).await;
    vn.tick().await;
    assert_eq!(
        vn.status_of_output(&treasury).await.as_deref(),
        Some("credited")
    );
    vn
}

fn blank_request(party_kind: PartyKind, document_ids: Vec<Uuid>) -> KycApplicationRequest {
    KycApplicationRequest {
        party_kind,
        full_name: None,
        date_of_birth: None,
        nationality: None,
        address: None,
        national_id: None,
        phone: None,
        passport_number: None,
        tax_residency: None,
        dedicated_account_ref: None,
        legal_name: None,
        registration_number: None,
        representative_name: None,
        representative_id: None,
        document_ids,
        beneficial_owners: Vec::new(),
    }
}

fn vn_individual_request(national_id: &str, document_ids: Vec<Uuid>) -> KycApplicationRequest {
    KycApplicationRequest {
        full_name: Some("Nguyễn Văn A".to_string()),
        date_of_birth: Some("1990-01-31".to_string()),
        nationality: Some("VN".to_string()),
        address: Some("1 Le Loi, Ha Noi".to_string()),
        national_id: Some(national_id.to_string()),
        phone: Some("+84912345678".to_string()),
        ..blank_request(PartyKind::VnIndividual, document_ids)
    }
}

fn foreign_individual_request(passport: &str, document_ids: Vec<Uuid>) -> KycApplicationRequest {
    KycApplicationRequest {
        full_name: Some("John Smith".to_string()),
        date_of_birth: Some("1985-06-15".to_string()),
        nationality: Some("US".to_string()),
        address: Some("1 Main St, Springfield".to_string()),
        passport_number: Some(passport.to_string()),
        tax_residency: Some("US".to_string()),
        dedicated_account_ref: Some(DEDICATED.to_string()),
        ..blank_request(PartyKind::ForeignIndividual, document_ids)
    }
}

fn vn_organization_request(
    registration: &str,
    owner_national_id: &str,
    document_ids: Vec<Uuid>,
) -> KycApplicationRequest {
    KycApplicationRequest {
        legal_name: Some(format!("Cong ty {registration}")),
        registration_number: Some(registration.to_string()),
        address: Some("2 Nguyen Hue, TP HCM".to_string()),
        representative_name: Some("Tran B".to_string()),
        representative_id: Some("001234567890".to_string()),
        beneficial_owners: vec![KycBeneficialOwner {
            full_name: "Le C".to_string(),
            id_kind: KycIdKind::NationalId,
            id_number: owner_national_id.to_string(),
            nationality: None,
        }],
        ..blank_request(PartyKind::VnOrganization, document_ids)
    }
}

async fn scalar_i64(db: &Db, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(&db.postgres)
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"))
}

async fn scalar_text(db: &Db, sql: &str) -> i128 {
    let text: String = sqlx::query_scalar(sql)
        .fetch_one(&db.postgres)
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
    text.parse().expect("integer")
}

/// Credit minus debit of one ledger account for one token, all owners.
async fn net_credit(db: &Db, account: &str, token: &str) -> i128 {
    scalar_text(
        db,
        &format!(
            "SELECT COALESCE(SUM(credit - debit), 0)::TEXT FROM ledger_entries \
             WHERE account = '{account}' AND token_ticker = '{token}'"
        ),
    )
    .await
}

async fn engine_events_for(db: &Db, command_id: Uuid) -> i64 {
    scalar_i64(
        db,
        "SELECT COUNT(*) FROM engine_events WHERE command_id = $1",
        command_id,
    )
    .await
}

async fn ledger_lines_of(db: &Db, account_id: Uuid) -> i64 {
    scalar_i64(
        db,
        "SELECT COUNT(*) FROM ledger_entries WHERE owner_account_id = $1",
        account_id,
    )
    .await
}

async fn signatures_of(db: &Db, withdrawal_id: Uuid) -> i64 {
    scalar_i64(
        db,
        "SELECT COUNT(*) FROM withdrawal_signatures s JOIN withdrawal_attempts a ON a.id = s.attempt_id
         WHERE a.withdrawal_id = $1",
        withdrawal_id,
    )
    .await
}

impl Vn {
    fn db(&self) -> &Db {
        self.server.db()
    }

    // ---- accounts -----------------------------------------------------------------

    async fn account(&self, account_id: Uuid) -> Account {
        self.db().get_account(account_id).await.expect("account")
    }

    async fn approve_with(
        &self,
        address: &str,
        kinds: &[&str],
        build: impl FnOnce(Vec<Uuid>) -> KycApplicationRequest,
    ) -> Account {
        let (account, _) = self
            .db()
            .get_or_create_account(address)
            .await
            .expect("account");
        let mut document_ids = Vec::new();
        for kind in kinds {
            let stored = documents::store_document(
                self.db(),
                &self.keys,
                self.store.path(),
                account.id,
                kind,
                &JPEG,
            )
            .await
            .expect("store document");
            document_ids.push(stored.id);
        }
        let application_id = applications::submit(
            self.db(),
            &self.keys,
            &account,
            &build(document_ids),
            Some(LOCALHOST),
        )
        .await
        .expect("submit");
        self.db()
            .insert_screening_result(&NewScreeningResult {
                application_id,
                list_name: "test-list",
                list_version: "2026-12",
                outcome: "clear",
                decided_by: self.staff,
                notes: None,
            })
            .await
            .expect("screening");
        self.set_status(account.id, AccountStatus::Approved).await;
        self.account(account.id).await
    }

    async fn approve_vn_individual(&self, address: &str, national_id: &str) -> Account {
        self.approve_with(address, &VN_INDIVIDUAL_DOCS, |docs| {
            vn_individual_request(national_id, docs)
        })
        .await
    }

    async fn approve_foreign_individual(&self, address: &str, passport: &str) -> Account {
        self.approve_with(address, &FOREIGN_INDIVIDUAL_DOCS, |docs| {
            foreign_individual_request(passport, docs)
        })
        .await
    }

    async fn approve_vn_organization(
        &self,
        address: &str,
        registration: &str,
        owner_national_id: &str,
    ) -> Account {
        self.approve_with(address, &ORGANIZATION_DOCS, |docs| {
            vn_organization_request(registration, owner_national_id, docs)
        })
        .await
    }

    async fn set_status(&self, account_id: Uuid, status: AccountStatus) {
        self.db()
            .apply_account_status(account_id, status, self.staff, Some("phase c test"))
            .await
            .unwrap_or_else(|error| panic!("apply {status}: {error}"));
    }

    async fn session(&self, address: &str) -> String {
        helpers::open_session(self.db(), address)
            .await
            .expect("session")
            .token
    }

    async fn balance(&self, account_id: Uuid, token: &str) -> (u128, u128, u128) {
        match self.db().get_balance(account_id, token).await {
            Ok(balance) => (balance.available, balance.locked, balance.withdrawing),
            Err(_) => (0, 0, 0),
        }
    }

    async fn available(&self, account_id: Uuid, token: &str) -> u128 {
        self.balance(account_id, token).await.0
    }

    // ---- sim chain ----------------------------------------------------------------

    async fn tick(&self) -> Vec<ChainRecon> {
        backend::custody::tick(self.db(), &SimChain)
            .await
            .expect("custody tick")
    }

    async fn recon(&self, token: &str) -> ChainRecon {
        self.tick()
            .await
            .into_iter()
            .find(|recon| recon.token == token)
            .expect("reconciliation of token")
    }

    fn next_height(&self) -> i32 {
        self.tip.fetch_add(1, Ordering::SeqCst) + 1
    }

    async fn advance_to(&self, tip: i32) {
        self.tip.fetch_max(tip, Ordering::SeqCst);
        for token in [BASE, MEMO] {
            if policy::effective_policy(&self.db().postgres, venue::VN, token)
                .await
                .expect("policy")
                .is_some()
            {
                sim::sim_advance(self.db(), token, tip)
                    .await
                    .expect("advance");
            }
        }
    }

    async fn observe(
        &self,
        source: &str,
        token: &str,
        tx_hash: &str,
        address: &str,
        amount: u128,
        memo: Option<&str>,
        height: i32,
        block_hash: &str,
    ) {
        sim::sim_observe(
            self.db(),
            &SimObservation {
                source: source.to_string(),
                token: token.to_string(),
                tx_hash: tx_hash.to_string(),
                output_index: 0,
                address: address.to_string(),
                memo: memo.map(str::to_string),
                amount,
                block_height: height,
                block_hash: block_hash.to_string(),
                tip_height: height,
            },
        )
        .await
        .expect("observe");
    }

    /// Both sources see one output in a new block. Returns `(tx_hash, height)`.
    async fn deposit_to(
        &self,
        token: &str,
        address: &str,
        amount: u128,
        memo: Option<&str>,
    ) -> (String, i32) {
        let height = self.next_height();
        let tx_hash = format!("dep-{}", Uuid::new_v4().simple());
        for source in SOURCES {
            self.observe(
                source,
                token,
                &tx_hash,
                address,
                amount,
                memo,
                height,
                &block(height),
            )
            .await;
        }
        (tx_hash, height)
    }

    async fn deposit_address(&self, account: &Account, token: &str) -> addresses::CustodyAddress {
        addresses::deposit_address(self.db(), account, token)
            .await
            .expect("deposit address")
    }

    /// Deposit to the owner's address and bury it to credit depth. Returns `(tx_hash, height)`.
    async fn credit_deposit(&self, account: &Account, amount: u128) -> (String, i32) {
        let address = self.deposit_address(account, BASE).await;
        let (tx_hash, height) = self
            .deposit_to(BASE, &address.address, amount, address.memo.as_deref())
            .await;
        self.advance_to(height + CREDIT_DEPTH - 1).await;
        self.tick().await;
        assert_eq!(
            self.transfer_status(&tx_hash).await.as_deref(),
            Some("credited")
        );
        (tx_hash, height)
    }

    async fn transfer_status(&self, tx_hash: &str) -> Option<String> {
        sqlx::query_scalar("SELECT status::TEXT FROM chain_transfers WHERE tx_hash = $1")
            .bind(tx_hash)
            .fetch_optional(&self.db().postgres)
            .await
            .expect("transfer status")
    }

    async fn status_of_output(&self, address: &str) -> Option<String> {
        sqlx::query_scalar("SELECT status::TEXT FROM chain_transfers WHERE address = $1 ORDER BY created_at DESC LIMIT 1")
            .bind(address)
            .fetch_optional(&self.db().postgres)
            .await
            .expect("transfer status")
    }

    async fn transfer_id(&self, tx_hash: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM chain_transfers WHERE tx_hash = $1")
            .bind(tx_hash)
            .fetch_one(&self.db().postgres)
            .await
            .expect("transfer id")
    }

    async fn suspense_of(&self, tx_hash: &str) -> i128 {
        scalar_text(
            self.db(),
            &format!(
                "SELECT COALESCE(SUM(le.credit - le.debit), 0)::TEXT FROM ledger_entries le
                 JOIN chain_transfers ct ON ct.id = le.chain_transfer_id
                 WHERE ct.tx_hash = '{tx_hash}' AND le.account = 'suspense'"
            ),
        )
        .await
    }

    async fn lines_of_hash(&self, tx_hash: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM ledger_entries le JOIN chain_transfers ct ON ct.id = le.chain_transfer_id WHERE ct.tx_hash = $1",
        )
        .bind(tx_hash)
        .fetch_one(&self.db().postgres)
        .await
        .expect("lines of hash")
    }

    async fn controls(&self, token: &str) -> policy::AssetControls {
        policy::controls(&self.db().postgres, venue::VN, token)
            .await
            .expect("controls")
            .expect("controls row")
    }

    async fn screen_clear(&self, destination: &str) {
        withdrawals::screen_address(
            self.db(),
            self.staff,
            BASE,
            destination,
            "sanctions",
            "2026-12",
            "clear",
        )
        .await
        .expect("screening");
    }

    // ---- HTTP ---------------------------------------------------------------------

    async fn post(&self, token: &str, path: &str, body: Value) -> Reply {
        let response = self
            .client
            .post(self.server.url(path))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .expect("post");
        let status = response.status().as_u16();
        Reply {
            status,
            body: response.json().await.unwrap_or(Value::Null),
        }
    }

    async fn get(&self, token: &str, path: &str) -> Reply {
        let response = self
            .client
            .get(self.server.url(path))
            .bearer_auth(token)
            .send()
            .await
            .expect("get");
        let status = response.status().as_u16();
        Reply {
            status,
            body: response.json().await.unwrap_or(Value::Null),
        }
    }

    async fn place(&self, token: &str, side: Side, price: u128, size: u128) -> (Uuid, Reply) {
        let command_id = Uuid::new_v4();
        let reply = self
            .post(
                token,
                "/api/trade",
                json!({
                    "type": "place_order",
                    "command_id": command_id,
                    "market_id": self.market.id,
                    "side": side,
                    "order_type": "limit",
                    "price": price.to_string(),
                    "size": size.to_string(),
                }),
            )
            .await;
        (command_id, reply)
    }

    fn withdrawal_body(
        &self,
        command_id: Uuid,
        amount: u128,
        destination: &str,
        beneficiary: bool,
    ) -> Value {
        let mut body = json!({
            "command_id": command_id,
            "token": BASE,
            "amount": amount.to_string(),
            "destination": destination,
        });
        if beneficiary {
            body["beneficiary"] = json!({
                "full_name": "Receiver Person",
                "address": "9 Pho Hue, Ha Noi",
                "wallet_address": destination,
            });
        }
        body
    }

    async fn withdraw(&self, token: &str, amount: u128, destination: &str) -> Reply {
        let body = self.withdrawal_body(Uuid::new_v4(), amount, destination, true);
        self.post(token, "/api/withdrawals", body).await
    }

    async fn withdrawal_status(&self, id: Uuid) -> String {
        withdrawals::get(self.db(), id)
            .await
            .expect("get")
            .expect("withdrawal")
            .status
    }

    // ---- VND gateway --------------------------------------------------------------

    async fn enable_fiat(&self) {
        for (purpose, number) in [
            ("client", "1100110011"),
            ("fee_tax", "2200220022"),
            ("house", "3300330033"),
        ] {
            fiat::insert_venue_bank_account(self.db(), &self.keys, purpose, number)
                .await
                .expect("venue bank account");
        }
        policy::enable_fiat(self.db(), self.staff)
            .await
            .expect("enable fiat");
    }

    async fn statement(
        &self,
        amount: i128,
        narrative: &str,
        account: Option<&str>,
        name: Option<&str>,
    ) -> fiat::Imported {
        fiat::sim_statement(
            self.db(),
            &self.keys,
            "client",
            &StatementLine {
                bank_ref: format!("ref-{}", Uuid::new_v4().simple()),
                amount,
                narrative: narrative.to_string(),
                counterparty_account: account.map(str::to_string),
                counterparty_name: name.map(str::to_string),
                reported_balance: None,
                outcome: None,
            },
        )
        .await
        .expect("statement")
    }

    async fn assert_invariants(&self) {
        let rows = invariant_rows(self.db()).await.expect("invariants");
        assert!(rows.is_empty(), "ledger invariants: {rows:?}");
    }
}

// ============================================================================
// Foundation
// ============================================================================

/// Two withdrawals racing for one balance: the projection lock lets exactly one through.
#[tokio::test]
async fn parallel_withdrawals_lock_one_balance() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("par-a", "001090000001").await;
    vn.credit_deposit(&account, 1_000).await;
    let token = vn.session("par-a").await;
    let destination = sim_address();
    let (first, second) = tokio::join!(
        vn.withdraw(&token, 700, &destination),
        vn.withdraw(&token, 700, &destination)
    );
    let statuses = [first.status, second.status];
    assert!(statuses.contains(&200), "{first:?} {second:?}");
    let refused = if first.status == 200 { &second } else { &first };
    refused.rejected(400, "INSUFFICIENT_BALANCE");
    let (available, locked, _) = vn.balance(account.id, BASE).await;
    assert_eq!((available, locked), (300, 700));
    assert_eq!(
        scalar_i64(
            vn.db(),
            "SELECT COUNT(*) FROM withdrawal_requests WHERE account_id = $1",
            account.id
        )
        .await,
        1
    );
    vn.assert_invariants().await;
}

// ============================================================================
// Deposits
// ============================================================================

/// WAL-1. Before credit depth the deposit sits in suspense; after it, available, and a limit
/// order locks exactly that amount.
#[tokio::test]
async fn wal1_deposit_credits_at_depth_and_trades() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("wal1", "001090000011").await;
    let address = vn.deposit_address(&account, BASE).await;
    let (tx_hash, height) = vn
        .deposit_to(BASE, &address.address, 100_000_000, None)
        .await;
    vn.advance_to(height + CREDIT_DEPTH - 2).await;
    vn.tick().await;
    assert_eq!(vn.suspense_of(&tx_hash).await, 100_000_000);
    assert_eq!(vn.available(account.id, BASE).await, 0);
    assert_eq!(vn.transfer_status(&tx_hash).await.as_deref(), Some("seen"));

    vn.advance_to(height + CREDIT_DEPTH - 1).await;
    vn.tick().await;
    assert_eq!(vn.suspense_of(&tx_hash).await, 0);
    assert_eq!(vn.available(account.id, BASE).await, 100_000_000);
    assert_eq!(
        vn.transfer_status(&tx_hash).await.as_deref(),
        Some("credited")
    );

    let token = vn.session("wal1").await;
    let (_, reply) = vn.place(&token, Side::Sell, PRICE, 100_000_000).await;
    reply.ok();
    let (available, locked, _) = vn.balance(account.id, BASE).await;
    assert_eq!((available, locked), (0, 100_000_000));

    let listed = vn.get(&token, "/api/deposits").await;
    listed.ok();
    assert_eq!(listed.body["deposits"][0]["status"], "credited");
    vn.assert_invariants().await;
}

/// WAL-2. Below credit depth an order needing the pending amount is refused before the journal.
#[tokio::test]
async fn wal2_pending_deposit_cannot_trade() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("wal2", "001090000021").await;
    let address = vn.deposit_address(&account, BASE).await;
    let (tx_hash, height) = vn
        .deposit_to(BASE, &address.address, 100_000_000, None)
        .await;
    vn.advance_to(height).await;
    vn.tick().await;
    assert_eq!(vn.suspense_of(&tx_hash).await, 100_000_000);

    let token = vn.session("wal2").await;
    let (command_id, reply) = vn.place(&token, Side::Sell, PRICE, 100_000_000).await;
    assert_eq!(reply.body["code"], "INSUFFICIENT_BALANCE", "{}", reply.body);
    assert_eq!(engine_events_for(vn.db(), command_id).await, 0);
    assert_eq!(
        scalar_i64(
            vn.db(),
            "SELECT COUNT(*) FROM orders WHERE account_id = $1",
            account.id
        )
        .await,
        0
    );
    vn.assert_invariants().await;
}

/// Dust under `dust_atoms` stays in suspense without an owner.
#[tokio::test]
async fn dust_deposit_is_held_without_owner() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("dust", "001090000031").await;
    let address = vn.deposit_address(&account, BASE).await;
    let (tx_hash, height) = vn.deposit_to(BASE, &address.address, DUST - 1, None).await;
    vn.advance_to(height + FINAL_DEPTH).await;
    vn.tick().await;
    assert_eq!(vn.transfer_status(&tx_hash).await.as_deref(), Some("held"));
    assert_eq!(vn.suspense_of(&tx_hash).await, (DUST - 1) as i128);
    assert_eq!(vn.available(account.id, BASE).await, 0);
    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT le.owner_account_id FROM ledger_entries le JOIN chain_transfers ct ON ct.id = le.chain_transfer_id
         WHERE ct.tx_hash = $1 AND le.account = 'suspense'",
    )
    .bind(&tx_hash)
    .fetch_one(&vn.db().postgres)
    .await
    .expect("suspense owner");
    assert_eq!(owner, None);
    vn.assert_invariants().await;
}

/// STA-1. A suspended owner's deposit stays `seen`; back to approved, the next pass credits once.
#[tokio::test]
async fn sta1_suspended_account_is_not_credited_until_approved() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("sta1", "001090000041").await;
    let address = vn.deposit_address(&account, BASE).await;
    vn.set_status(account.id, AccountStatus::Suspended).await;
    let (tx_hash, height) = vn.deposit_to(BASE, &address.address, 5_000, None).await;
    vn.advance_to(height + CREDIT_DEPTH).await;
    vn.tick().await;
    assert_eq!(vn.transfer_status(&tx_hash).await.as_deref(), Some("seen"));
    assert_eq!(vn.available(account.id, BASE).await, 0);

    vn.set_status(account.id, AccountStatus::Approved).await;
    vn.tick().await;
    vn.tick().await;
    assert_eq!(vn.available(account.id, BASE).await, 5_000);
    let id = vn.transfer_id(&tx_hash).await;
    assert_eq!(
        scalar_i64(
            vn.db(),
            "SELECT COUNT(*) FROM ledger_entries WHERE chain_transfer_id = $1 AND business_code = 'deposit_credit' AND account = 'client_available'",
            id
        )
        .await,
        1
    );
    vn.assert_invariants().await;
}

/// SRC-1. One source alone writes nothing to the ledger.
#[tokio::test]
async fn src1_single_source_writes_no_ledger() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("src1", "001090000051").await;
    let address = vn.deposit_address(&account, BASE).await;
    let height = vn.next_height();
    let tx_hash = format!("dep-{}", Uuid::new_v4().simple());
    vn.observe(
        "alpha",
        BASE,
        &tx_hash,
        &address.address,
        10_000,
        None,
        height,
        &block(height),
    )
    .await;
    vn.advance_to(height + FINAL_DEPTH).await;
    vn.tick().await;
    assert_eq!(vn.lines_of_hash(&tx_hash).await, 0);
    assert_eq!(vn.transfer_status(&tx_hash).await, None);
    assert_eq!(vn.available(account.id, BASE).await, 0);
}

/// SRC-2. Two sources with different block hashes: `review`, `sources_disagree`, withdrawals off.
#[tokio::test]
async fn src2_sources_disagree_halts_withdrawals() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("src2", "001090000061").await;
    let address = vn.deposit_address(&account, BASE).await;
    let height = vn.next_height();
    let tx_hash = format!("dep-{}", Uuid::new_v4().simple());
    vn.observe(
        "alpha",
        BASE,
        &tx_hash,
        &address.address,
        10_000,
        None,
        height,
        "fork-a",
    )
    .await;
    vn.observe(
        "beta",
        BASE,
        &tx_hash,
        &address.address,
        10_000,
        None,
        height,
        "fork-b",
    )
    .await;
    vn.advance_to(height + FINAL_DEPTH).await;
    let recon = vn.recon(BASE).await;
    assert_eq!(
        vn.transfer_status(&tx_hash).await.as_deref(),
        Some("review")
    );
    assert!(!recon.clean);
    assert!(
        recon
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("sources_disagree"),
        "{recon:?}"
    );
    assert!(!vn.controls(BASE).await.withdrawals_enabled);
    assert_eq!(vn.lines_of_hash(&tx_hash).await, 0);
}

/// WAL-3, chain part. Wrong memo under `requires_memo`: `held`, available unchanged.
#[tokio::test]
async fn wal3_wrong_memo_is_held() {
    let vn = setup_vn().await;
    vn.db()
        .create_token(MEMO.to_string(), 0, "Memo Token".to_string())
        .await
        .expect("MEMO");
    chain_asset(vn.db(), MEMO, vn.staff, true).await;
    let account = vn.approve_vn_individual("wal3-memo", "001090000071").await;
    let address = vn.deposit_address(&account, MEMO).await;
    let memo = address.memo.clone().expect("memo");
    let (tx_hash, height) = vn
        .deposit_to(MEMO, &address.address, 10_000, Some("not-the-memo"))
        .await;
    vn.advance_to(height + FINAL_DEPTH).await;
    vn.tick().await;
    assert_eq!(vn.transfer_status(&tx_hash).await.as_deref(), Some("held"));
    assert_eq!(vn.available(account.id, MEMO).await, 0);

    let (good, height) = vn
        .deposit_to(MEMO, &address.address, 10_000, Some(&memo))
        .await;
    vn.advance_to(height + CREDIT_DEPTH).await;
    vn.tick().await;
    assert_eq!(vn.transfer_status(&good).await.as_deref(), Some("credited"));
    assert_eq!(vn.available(account.id, MEMO).await, 10_000);
    vn.assert_invariants().await;
}

/// WAL-4. Credited 100, 30 left after a sale, reorg on both sources: available 0, shortfall 70,
/// custody down 100, account restricted, another customer untouched.
#[tokio::test]
async fn wal4_reorg_after_credit_opens_shortfall_and_restricts() {
    let vn = setup_vn().await;
    let seller = vn
        .approve_vn_individual("wal4-seller", "001090000081")
        .await;
    let buyer = vn.approve_vn_individual("wal4-buyer", "001090000082").await;
    vn.db()
        .credit_opening(buyer.id, VND, 10_000_000)
        .await
        .expect("vnd faucet");
    let (tx_hash, height) = vn.credit_deposit(&seller, 100).await;

    let buyer_token = vn.session("wal4-buyer").await;
    let seller_token = vn.session("wal4-seller").await;
    vn.place(&buyer_token, Side::Buy, PRICE, 70).await.1.ok();
    vn.place(&seller_token, Side::Sell, PRICE, 70).await.1.ok();
    assert_eq!(vn.balance(seller.id, BASE).await, (30, 0, 0));
    let buyer_before = vn.balance(buyer.id, BASE).await;
    let custody_before = -net_credit(vn.db(), "client_custody", BASE).await;

    for source in SOURCES {
        sim::sim_reorg(vn.db(), source, BASE, height, &format!("reorg-{height}"))
            .await
            .expect("reorg");
    }
    vn.tick().await;
    assert_eq!(
        vn.transfer_status(&tx_hash).await.as_deref(),
        Some("reversed")
    );
    assert_eq!(vn.balance(seller.id, BASE).await, (0, 0, 0));
    assert_eq!(-net_credit(vn.db(), "shortfall", BASE).await, 70);
    assert_eq!(
        custody_before - (-net_credit(vn.db(), "client_custody", BASE).await),
        100
    );
    assert_eq!(
        vn.account(seller.id).await.status,
        AccountStatus::Restricted
    );
    assert_eq!(vn.balance(buyer.id, BASE).await, buyer_before);

    vn.withdraw(&seller_token, 1, &sim_address())
        .await
        .rejected(403, "ACCOUNT_NOT_APPROVED");
    vn.assert_invariants().await;
}

// ============================================================================
// Withdrawals without the signer
// ============================================================================

/// REC-C. After the lock commits a new process sees one request; the same `command_id` locks
/// nothing more; cancel returns everything.
#[tokio::test]
async fn rec_c_lock_survives_restart_and_cancel_releases() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("recc", "001090000091").await;
    vn.credit_deposit(&account, 10_000).await;
    let token = vn.session("recc").await;
    let destination = sim_address();
    let command_id = Uuid::new_v4();
    let body = vn.withdrawal_body(command_id, 4_000, &destination, true);
    let first = vn.post(&token, "/api/withdrawals", body.clone()).await;
    first.ok();
    let id = first.id();

    let fresh = Db::connect_postgres_only(Some(vn.server.test_db.postgres_url.clone()))
        .await
        .expect("fresh process");
    assert_eq!(
        withdrawals::list(&fresh, account.id)
            .await
            .expect("list")
            .len(),
        1
    );
    let replay = vn.post(&token, "/api/withdrawals", body).await;
    replay.ok();
    assert_eq!(replay.id(), id);
    assert_eq!(vn.balance(account.id, BASE).await, (6_000, 4_000, 0));

    let conflicting = vn.withdrawal_body(command_id, 4_001, &destination, true);
    vn.post(&token, "/api/withdrawals", conflicting)
        .await
        .rejected(409, "COMMAND_CONFLICT");

    let cancelled = vn
        .post(&token, &format!("/api/withdrawals/{id}/cancel"), json!({}))
        .await;
    cancelled.ok();
    assert_eq!(cancelled.body["status"], "cancelled");
    assert_eq!(vn.balance(account.id, BASE).await, (10_000, 0, 0));
    vn.assert_invariants().await;
}

/// BEN-1. No rate: one atom still needs a beneficiary. One unit under the threshold: not needed.
/// At the threshold: needed again.
#[tokio::test]
async fn ben1_beneficiary_threshold_uses_rate_and_mark() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("ben1", "001090000101").await;
    vn.credit_deposit(&account, 10_000).await;
    let token = vn.session("ben1").await;
    let destination = sim_address();

    let bare = vn.withdrawal_body(Uuid::new_v4(), 1, &destination, false);
    vn.post(&token, "/api/withdrawals", bare)
        .await
        .rejected(400, "BENEFICIARY_REQUIRED");
    assert_eq!(vn.available(account.id, BASE).await, 10_000);
    let preview = vn
        .post(
            &token,
            "/api/withdrawals/preview",
            json!({ "token": BASE, "amount": "1" }),
        )
        .await;
    preview.ok();
    assert_eq!(preview.body["beneficiary_required"], true);
    assert_eq!(preview.body["beneficiary_reason"], "NO_VND_PRICE");

    // Threshold: 100_000 cents at 25_000 VND/USD = 25_000_000 VND.
    let now = Utc::now();
    insert_fx_rate(vn.db(), 25_000, 1, now - Duration::seconds(30))
        .await
        .expect("fx");
    insert_price_mark(
        vn.db(),
        BASE,
        24_999_999,
        1,
        now - Duration::seconds(30),
        vn.staff,
    )
    .await
    .expect("mark");
    let under = vn.withdrawal_body(Uuid::new_v4(), 1, &destination, false);
    vn.post(&token, "/api/withdrawals", under).await.ok();
    assert_eq!(vn.balance(account.id, BASE).await.1, 1);

    insert_price_mark(
        vn.db(),
        BASE,
        25_000_000,
        1,
        now - Duration::seconds(10),
        vn.staff,
    )
    .await
    .expect("mark");
    let at = vn.withdrawal_body(Uuid::new_v4(), 1, &destination, false);
    vn.post(&token, "/api/withdrawals", at)
        .await
        .rejected(400, "BENEFICIARY_REQUIRED");
    assert_eq!(vn.balance(account.id, BASE).await, (9_999, 1, 0));
    vn.assert_invariants().await;
}

/// Gates before the lock: bad address, own custody address, sanctions hit releases the lock.
#[tokio::test]
async fn withdrawal_gates_and_sanctions_release() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("gates", "001090000111").await;
    vn.credit_deposit(&account, 10_000).await;
    let token = vn.session("gates").await;
    vn.withdraw(&token, 1_000, "not-an-address")
        .await
        .rejected(400, "ADDRESS_INVALID");
    let own = vn.hot.clone();
    vn.withdraw(&token, 1_000, &own)
        .await
        .rejected(400, "ADDRESS_BLOCKED");
    assert_eq!(vn.available(account.id, BASE).await, 10_000);

    let destination = sim_address();
    let reply = vn.withdraw(&token, 1_000, &destination).await;
    reply.ok();
    assert_eq!(reply.body["status"], "requested");
    withdrawals::screen_address(
        vn.db(),
        vn.staff,
        BASE,
        &destination,
        "sanctions",
        "2026-12",
        "hit_sanctions",
    )
    .await
    .expect("screen");
    vn.tick().await;
    assert_eq!(vn.withdrawal_status(reply.id()).await, "rejected");
    assert_eq!(vn.balance(account.id, BASE).await, (10_000, 0, 0));
    vn.assert_invariants().await;
}

/// ISO-C. B never sees A's addresses or hashes; B naming A's account is `FORBIDDEN`.
#[tokio::test]
async fn iso_c_owner_only_transfer_lists() {
    let vn = setup_vn().await;
    let a = vn.approve_vn_individual("iso-a", "001090000121").await;
    let _b = vn.approve_vn_individual("iso-b", "001090000122").await;
    let (tx_hash, _) = vn.credit_deposit(&a, 10_000).await;
    let a_address = vn.deposit_address(&a, BASE).await.address;
    let a_token = vn.session("iso-a").await;
    let destination = sim_address();
    vn.withdraw(&a_token, 1_000, &destination).await.ok();

    let b_token = vn.session("iso-b").await;
    for path in ["/api/deposits", "/api/withdrawals"] {
        let reply = vn.get(&b_token, path).await;
        reply.ok();
        let text = reply.body.to_string();
        assert!(
            !text.contains(&tx_hash) && !text.contains(&a_address) && !text.contains(&destination),
            "{text}"
        );
        vn.get(&b_token, &format!("{path}?account_id={}", a.id))
            .await
            .rejected(403, "FORBIDDEN");
    }
    let mine = vn.get(&a_token, "/api/deposits").await;
    assert!(mine.body.to_string().contains(&tx_hash));
}

/// FAUCET-C. A token with a policy refuses the faucet and writes nothing; others still work.
#[tokio::test]
async fn faucet_c_refuses_custody_assets() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("faucet", "001090000131").await;
    let before = ledger_lines_of(vn.db(), account.id).await;
    let refused = vn.db().credit_opening(account.id, BASE, 1_000).await;
    assert!(
        matches!(refused, Err(ExchangeError::CustodyAsset)),
        "{refused:?}"
    );
    assert_eq!(ledger_lines_of(vn.db(), account.id).await, before);
    let balance = vn
        .db()
        .credit_opening(account.id, VND, 1_000)
        .await
        .expect("vnd faucet");
    assert_eq!(balance.available, 1_000);
}

/// Public transfer policy: what a sender needs, nothing about tiers.
#[tokio::test]
async fn transfer_policy_is_public_and_limited() {
    let vn = setup_vn().await;
    let response = vn
        .client
        .get(vn.server.url("/api/transfers/policy?token=BASE"))
        .send()
        .await
        .expect("policy");
    assert_eq!(response.status().as_u16(), 200);
    let body: Value = response.json().await.expect("json");
    assert_eq!(body["dust_atoms"], DUST.to_string());
    assert_eq!(body["confirmations_credit"], CREDIT_DEPTH);
    assert!(body.get("hot_per_tx").is_none());
}

/// LOT-1. A Vietnamese organization's deposit opens a lot with unknown cost; selling it records
/// a disposal on that lot with a null cost.
#[tokio::test]
async fn lot1_deposit_opens_lot_with_null_cost() {
    let vn = setup_vn().await;
    let org = vn
        .approve_vn_organization("lot1-org", "0101234567", "001090000141")
        .await;
    let buyer = vn.approve_vn_individual("lot1-buyer", "001090000142").await;
    vn.db()
        .credit_opening(buyer.id, VND, 100_000_000)
        .await
        .expect("vnd faucet");
    let (tx_hash, _) = vn.credit_deposit(&org, 500).await;
    let transfer_id = vn.transfer_id(&tx_hash).await;
    let lot: (Uuid, String, Option<String>, Option<Uuid>) = sqlx::query_as(
        "SELECT id, source, original_cost_quote::TEXT, opened_by_deposit_id FROM tax_lots WHERE account_id = $1",
    )
    .bind(org.id)
    .fetch_one(&vn.db().postgres)
    .await
    .expect("lot");
    assert_eq!(lot.1, "deposit");
    assert_eq!(lot.2, None);
    assert_eq!(lot.3, Some(transfer_id));

    let buyer_token = vn.session("lot1-buyer").await;
    let org_token = vn.session("lot1-org").await;
    vn.place(&buyer_token, Side::Buy, PRICE, 500).await.1.ok();
    vn.place(&org_token, Side::Sell, PRICE, 500).await.1.ok();
    let disposal: (Option<Uuid>, Option<String>) = sqlx::query_as(
        "SELECT open_lot_id, cost_quote::TEXT FROM tax_lot_disposals WHERE open_lot_id = $1",
    )
    .bind(lot.0)
    .fetch_one(&vn.db().postgres)
    .await
    .expect("disposal");
    assert_eq!(disposal, (Some(lot.0), None));
    vn.assert_invariants().await;
}

/// SIG-LINK. Without `hot-signer` the router has no signing route.
#[cfg(not(feature = "hot-signer"))]
#[tokio::test]
async fn sig_link_api_has_no_signing_route() {
    let vn = setup_vn().await;
    for path in ["/api/sign", "/api/withdrawals/sign", "/api/signer"] {
        let response = vn
            .client
            .post(vn.server.url(path))
            .json(&json!({}))
            .send()
            .await
            .expect("post");
        assert_eq!(response.status().as_u16(), 404, "{path}");
    }
    let openapi: Value = vn
        .client
        .get(vn.server.url("/api/openapi.json"))
        .send()
        .await
        .expect("openapi")
        .json()
        .await
        .expect("json");
    let paths = openapi["paths"].as_object().expect("paths");
    assert!(
        paths
            .keys()
            .all(|path| !path.contains("sign") || path.contains("session")),
        "{:?}",
        paths.keys()
    );
}

// ============================================================================
// VND gateway
// ============================================================================

/// WAL-3, bank part. Right amount with a wrong reference, or the right reference with another
/// holder name: `bank_client` and `suspense` grow, available does not, the line is `unmatched`.
#[tokio::test]
async fn wal3_unmatched_bank_lines_are_not_credited() {
    let vn = setup_vn().await;
    vn.enable_fiat().await;
    let account = vn.approve_vn_individual("wal3-bank", "001090000151").await;
    let token = vn.session("wal3-bank").await;
    vn.post(
        &token,
        "/api/fiat/bank-accounts",
        json!({ "account_number": LINKED, "holder_name": "NGUYEN VAN A", "bank_code": "VCB" }),
    )
    .await
    .ok();
    let code = vn.get(&token, "/api/fiat/reference").await.body["code"]
        .as_str()
        .expect("code")
        .to_string();

    let wrong_ref = vn
        .statement(
            1_000_000,
            "nap tien EXWRONGCODE1",
            Some(LINKED),
            Some("Nguyen Van A"),
        )
        .await;
    assert_eq!(wrong_ref.status, "unmatched");
    let wrong_name = vn
        .statement(
            1_000_000,
            &format!("nap tien {code}"),
            Some(LINKED),
            Some("Tran Thi B"),
        )
        .await;
    assert_eq!(wrong_name.status, "unmatched");
    let wrong_account = vn
        .statement(
            1_000_000,
            &format!("nap tien {code}"),
            Some("5555666677"),
            Some("Nguyen Van A"),
        )
        .await;
    assert_eq!(wrong_account.status, "unmatched");
    assert_eq!(-net_credit(vn.db(), "bank_client", VND).await, 3_000_000);
    assert_eq!(net_credit(vn.db(), "suspense", VND).await, 3_000_000);
    assert_eq!(vn.available(account.id, VND).await, 0);

    let good = vn
        .statement(
            1_000_000,
            &format!("nap tien {}", code.to_lowercase()),
            Some(LINKED),
            Some("nguyễn văn a"),
        )
        .await;
    assert_eq!(good.status, "credited");
    assert_eq!(vn.available(account.id, VND).await, 1_000_000);
    let recon = fiat::reconcile(vn.db())
        .await
        .expect("recon")
        .expect("vnd recon");
    assert_eq!(recon.bank_gap, 0);
    vn.assert_invariants().await;
}

/// Two reconciliation officers rematch a deposit whose name and account already match,
/// even when the narrative lacks the reference. A wrong holder name cannot be rematched.
#[tokio::test]
async fn unmatched_deposit_can_be_rematched_or_returned() {
    let vn = setup_vn().await;
    vn.enable_fiat().await;
    grant_role(vn.db(), vn.staff, vn.staff_b, "reconciliation").await;
    grant_role(vn.db(), vn.staff_b, vn.staff, "reconciliation").await;
    let account = vn
        .approve_vn_individual("rematch-bank", "001090000171")
        .await;
    let token = vn.session("rematch-bank").await;
    vn.post(
        &token,
        "/api/fiat/bank-accounts",
        json!({ "account_number": LINKED, "holder_name": "NGUYEN VAN A", "bank_code": "VCB" }),
    )
    .await
    .ok();

    let wrong_ref = vn
        .statement(
            50_000_000,
            "EXTTMQVZBW6",
            Some(LINKED),
            Some("Tran Anh Tuan"),
        )
        .await;
    // The fixture profile name is NGUYEN VAN A, so this holder name stays unmatched and cannot rematch.
    assert_eq!(wrong_ref.status, "unmatched");
    let refused = fiat::unmatched::rematch(
        vn.db(),
        wrong_ref.statement_line_id.expect("line"),
        vn.staff,
        vn.staff_b,
        "sai ten chu",
    )
    .await;
    assert!(refused.is_err(), "{refused:?}");

    let held = vn
        .statement(2_000_000, "thieu ma", Some(LINKED), Some("Nguyen Van A"))
        .await;
    assert_eq!(held.status, "unmatched");
    let line_id = held.statement_line_id.expect("line");
    let same =
        fiat::unmatched::rematch(vn.db(), line_id, vn.staff, vn.staff, "cung mot nguoi").await;
    assert!(matches!(same, Err(ExchangeError::SelfApproval)), "{same:?}");
    fiat::unmatched::rematch(vn.db(), line_id, vn.staff, vn.staff_b, "ten va so da khop")
        .await
        .expect("rematch");
    assert_eq!(vn.available(account.id, VND).await, 2_000_000);

    let returning = vn
        .statement(3_000_000, "khong khop", Some(LINKED), Some("Nguyen Van A"))
        .await;
    assert_eq!(returning.status, "unmatched");
    let return_id = returning.statement_line_id.expect("line");
    fiat::unmatched::refund(
        vn.db(),
        &vn.keys,
        return_id,
        vn.staff,
        vn.staff_b,
        "khach xin hoan",
    )
    .await
    .expect("refund");
    let reference: String = sqlx::query_scalar(
        "SELECT reference_code FROM fiat_unmatched_actions WHERE statement_line_id = $1 AND kind = 'refund'",
    )
    .bind(return_id)
    .fetch_one(&vn.db().postgres)
    .await
    .expect("reference");
    let paid = vn
        .statement(
            -3_000_000,
            &format!("chi tra {reference}"),
            Some(LINKED),
            None,
        )
        .await;
    assert_eq!(paid.status, "settled");
    let inbound: String =
        sqlx::query_scalar("SELECT status FROM bank_statement_lines WHERE id = $1")
            .bind(return_id)
            .fetch_one(&vn.db().postgres)
            .await
            .expect("status");
    assert_eq!(inbound, "returned");
    assert_eq!(vn.available(account.id, VND).await, 2_000_000);
    assert_eq!(net_credit(vn.db(), "suspense", VND).await, 50_000_000);
    let recon = fiat::reconcile(vn.db())
        .await
        .expect("recon")
        .expect("vnd recon");
    assert!(recon.clean, "{recon:?}");
    vn.assert_invariants().await;
}

/// FRN-1. A foreign customer is credited only from the dedicated account; a VND withdrawal to
/// another account is refused before the lock.
#[tokio::test]
async fn frn1_foreign_customer_uses_dedicated_account_only() {
    let vn = setup_vn().await;
    vn.enable_fiat().await;
    let account = vn.approve_foreign_individual("frn1", "P9000001").await;
    let token = vn.session("frn1").await;
    let code = vn.get(&token, "/api/fiat/reference").await.body["code"]
        .as_str()
        .expect("code")
        .to_string();
    vn.post(
        &token,
        "/api/fiat/bank-accounts",
        json!({ "account_number": LINKED, "holder_name": "John Smith", "bank_code": "VCB" }),
    )
    .await
    .rejected(400, "DEDICATED_ACCOUNT_INVALID");

    let elsewhere = vn
        .statement(
            2_000_000,
            &format!("deposit {code}"),
            Some(LINKED),
            Some("John Smith"),
        )
        .await;
    assert_eq!(elsewhere.status, "unmatched");
    assert_eq!(vn.available(account.id, VND).await, 0);
    let dedicated = vn
        .statement(
            2_000_000,
            &format!("deposit {code}"),
            Some(DEDICATED),
            Some("JOHN SMITH"),
        )
        .await;
    assert_eq!(dedicated.status, "credited");
    assert_eq!(vn.available(account.id, VND).await, 2_000_000);

    let body = json!({
        "command_id": Uuid::new_v4(),
        "token": VND,
        "amount": "500000",
        "destination": LINKED,
        "purpose": "tra tien hang",
        "beneficiary": { "full_name": "John Smith", "address": "1 Main St", "account_number": LINKED },
    });
    vn.post(&token, "/api/withdrawals", body)
        .await
        .rejected(400, "DEDICATED_ACCOUNT_INVALID");
    assert_eq!(vn.balance(account.id, VND).await, (2_000_000, 0, 0));
    vn.assert_invariants().await;
}

/// VND withdrawal: lock, paid by the bank with the per-withdrawal code, `fiat_settle`, `final`.
#[tokio::test]
async fn vnd_withdrawal_settles_from_statement() {
    let vn = setup_vn().await;
    vn.enable_fiat().await;
    let account = vn.approve_vn_individual("vnd-out", "001090000161").await;
    let token = vn.session("vnd-out").await;
    vn.post(
        &token,
        "/api/fiat/bank-accounts",
        json!({ "account_number": LINKED, "holder_name": "Nguyen Van A", "bank_code": "VCB" }),
    )
    .await
    .ok();
    let code = vn.get(&token, "/api/fiat/reference").await.body["code"]
        .as_str()
        .expect("code")
        .to_string();
    vn.statement(3_000_000, &code, Some(LINKED), Some("Nguyen Van A"))
        .await;
    assert_eq!(vn.available(account.id, VND).await, 3_000_000);

    let body = json!({
        "command_id": Uuid::new_v4(),
        "token": VND,
        "amount": "1000000",
        "destination": LINKED,
        "purpose": "rut tien",
        "beneficiary": { "full_name": "Nguyen Van A", "address": "1 Le Loi", "account_number": LINKED },
    });
    let reply = vn.post(&token, "/api/withdrawals", body).await;
    reply.ok();
    let id = reply.id();
    assert_eq!(reply.body["status"], "approved");
    assert_eq!(vn.balance(account.id, VND).await, (2_000_000, 1_000_000, 0));

    let paid = vn
        .statement(
            -1_000_000,
            &format!("chi tra {}", withdrawals::payment_code(id)),
            Some(LINKED),
            None,
        )
        .await;
    assert_eq!(paid.status, "settled");
    assert_eq!(vn.withdrawal_status(id).await, "final");
    assert_eq!(vn.balance(account.id, VND).await, (2_000_000, 0, 0));
    let recon = fiat::reconcile(vn.db())
        .await
        .expect("recon")
        .expect("vnd recon");
    assert!(recon.clean, "{recon:?}");
    vn.assert_invariants().await;
}

/// WAL-7. After a credited chain deposit and a matched VND deposit, no faucet on either token:
/// `chain_gap = 0` and `bank_gap = 0`, and a sale with a VND fee keeps `bank_gap = 0`.
#[tokio::test]
async fn wal7_custody_and_bank_balances_match_ledger() {
    let vn = setup_vn().await;
    vn.enable_fiat().await;
    let seller = vn
        .approve_vn_individual("wal7-seller", "001090000171")
        .await;
    let buyer = vn.approve_vn_individual("wal7-buyer", "001090000172").await;
    let (_, height) = vn.credit_deposit(&seller, 1_000).await;

    let buyer_token = vn.session("wal7-buyer").await;
    vn.post(
        &buyer_token,
        "/api/fiat/bank-accounts",
        json!({ "account_number": LINKED, "holder_name": "Nguyen Van A", "bank_code": "VCB" }),
    )
    .await
    .ok();
    let code = vn.get(&buyer_token, "/api/fiat/reference").await.body["code"]
        .as_str()
        .expect("code")
        .to_string();
    assert_eq!(
        vn.statement(20_000_000, &code, Some(LINKED), Some("Nguyen Van A"))
            .await
            .status,
        "credited"
    );
    assert_eq!(vn.available(buyer.id, VND).await, 20_000_000);

    vn.advance_to(height + FINAL_DEPTH).await;
    let recon = vn.recon(BASE).await;
    assert!(recon.clean, "{recon:?}");
    assert_eq!(recon.chain_gap, 0);
    let bank = fiat::reconcile(vn.db())
        .await
        .expect("recon")
        .expect("vnd recon");
    assert_eq!(bank.bank_gap, 0);
    assert!(bank.clean, "{bank:?}");

    let seller_token = vn.session("wal7-seller").await;
    vn.place(&buyer_token, Side::Buy, PRICE, 1_000).await.1.ok();
    vn.place(&seller_token, Side::Sell, PRICE, 1_000)
        .await
        .1
        .ok();
    assert!(net_credit(vn.db(), "fee", VND).await > 0);
    let bank = fiat::reconcile(vn.db())
        .await
        .expect("recon")
        .expect("vnd recon");
    assert_eq!(bank.bank_gap, 0);
    assert!(bank.clean, "{bank:?}");
    assert_eq!(vn.recon(BASE).await.chain_gap, 0);
    vn.assert_invariants().await;
}

// ============================================================================
// Signing (hot-signer)
// ============================================================================

#[cfg(feature = "hot-signer")]
mod signing {
    use super::*;
    use backend::custody::signer::{self, SimSigner};
    use backend::custody::transfers;

    impl Vn {
        async fn sign_ready(&self) -> usize {
            signer::sign_ready(self.db(), &SimSigner)
                .await
                .expect("sign ready")
                .len()
        }

        async fn attempt_hash(&self, withdrawal_id: Uuid) -> Option<String> {
            sqlx::query_scalar(
                "SELECT tx_hash FROM withdrawal_attempts WHERE withdrawal_id = $1 AND tx_hash IS NOT NULL ORDER BY nonce DESC LIMIT 1",
            )
            .bind(withdrawal_id)
            .fetch_optional(&self.db().postgres)
            .await
            .expect("attempt hash")
        }

        /// Mine a broadcast hash on both sources and bury it to final depth.
        async fn mine_final(&self, tx_hash: &str) -> i32 {
            let height = self.next_height();
            sim::sim_mine(self.db(), BASE, tx_hash, &SOURCES, height, &block(height))
                .await
                .expect("mine");
            self.advance_to(height + FINAL_DEPTH - 1).await;
            height
        }

        /// A screened hot withdrawal of `amount`, through to `broadcast`.
        async fn hot_broadcast(&self, token: &str, amount: u128) -> (Uuid, String) {
            let destination = sim_address();
            self.screen_clear(&destination).await;
            let reply = self.withdraw(token, amount, &destination).await;
            reply.ok();
            let id = reply.id();
            assert_eq!(reply.body["status"], "approved", "{}", reply.body);
            assert_eq!(reply.body["tier"], "hot");
            self.tick().await;
            assert_eq!(self.sign_ready().await, 1);
            self.tick().await;
            assert_eq!(self.withdrawal_status(id).await, "broadcast");
            (id, self.attempt_hash(id).await.expect("hash"))
        }
    }

    /// WAL-6 and the hot path: sign, broadcast, final; signing again returns the same hash.
    #[tokio::test]
    async fn wal6_second_sign_returns_same_hash() {
        let vn = setup_vn().await;
        let account = vn.approve_vn_individual("wal6", "001090000201").await;
        vn.credit_deposit(&account, 100_000).await;
        let token = vn.session("wal6").await;
        let (id, hash) = vn.hot_broadcast(&token, 5_000).await;
        assert_eq!(vn.balance(account.id, BASE).await, (95_000, 0, 5_000));

        let again = signer::sign_withdrawal(vn.db(), &SimSigner, id)
            .await
            .expect("sign again")
            .expect("attempt");
        assert_eq!(SimChain_hash(&again.tx_body), hash);
        assert_eq!(
            scalar_i64(
                vn.db(),
                "SELECT COUNT(*) FROM withdrawal_attempts WHERE withdrawal_id = $1",
                id
            )
            .await,
            1
        );
        vn.tick().await;
        assert_eq!(vn.attempt_hash(id).await.as_deref(), Some(hash.as_str()));
        assert_eq!(vn.balance(account.id, BASE).await, (95_000, 0, 5_000));

        vn.mine_final(&hash).await;
        let recon = vn.recon(BASE).await;
        assert_eq!(vn.withdrawal_status(id).await, "final");
        assert_eq!(vn.balance(account.id, BASE).await, (95_000, 0, 0));
        assert_eq!(-net_credit(vn.db(), "network_fee", BASE).await, GAS as i128);
        assert!(recon.clean, "{recon:?}");
        vn.assert_invariants().await;
    }

    #[allow(non_snake_case)]
    fn SimChain_hash(body: &[u8]) -> String {
        use backend::custody::chain::ChainBroadcast;
        SimChain.hash_of(body)
    }

    /// Cancel and sign lock the same row: a signed request cannot be cancelled.
    #[tokio::test]
    async fn signed_withdrawal_cannot_be_cancelled() {
        let vn = setup_vn().await;
        let account = vn.approve_vn_individual("nocancel", "001090000211").await;
        vn.credit_deposit(&account, 100_000).await;
        let token = vn.session("nocancel").await;
        let (id, _) = vn.hot_broadcast(&token, 5_000).await;
        vn.post(&token, &format!("/api/withdrawals/{id}/cancel"), json!({}))
            .await
            .rejected(409, "WITHDRAWAL_SIGNED");
    }

    /// LIM-1. Hot goes to broadcast without staff. Warm needs two different staff. Above warm:
    /// `needs_cold`, `COLD_REQUIRED`, no signature.
    #[tokio::test]
    async fn lim1_hot_warm_cold_tiers() {
        let vn = setup_vn().await;
        let account = vn.approve_vn_individual("lim1", "001090000221").await;
        vn.credit_deposit(&account, 100_000_000).await;
        let token = vn.session("lim1").await;
        vn.hot_broadcast(&token, HOT_PER_TX).await;

        let destination = sim_address();
        vn.screen_clear(&destination).await;
        let warm = vn.withdraw(&token, HOT_PER_TX + 1, &destination).await;
        warm.ok();
        let warm_id = warm.id();
        assert_eq!(warm.body["status"], "awaiting_approval");
        assert_eq!(warm.body["tier"], "warm");
        vn.tick().await;
        assert!(signer::sign_withdrawal(vn.db(), &SimSigner, warm_id)
            .await
            .expect("sign")
            .is_none());
        assert_eq!(
            withdrawals::approve(vn.db(), warm_id, vn.staff)
                .await
                .expect("first"),
            "awaiting_approval"
        );
        let twice = withdrawals::approve(vn.db(), warm_id, vn.staff).await;
        assert!(
            matches!(twice, Err(ExchangeError::SelfApproval)),
            "{twice:?}"
        );
        assert_eq!(signatures_of(vn.db(), warm_id).await, 0);
        assert_eq!(
            withdrawals::approve(vn.db(), warm_id, vn.staff_b)
                .await
                .expect("second"),
            "approved"
        );
        vn.tick().await;
        assert!(signer::sign_withdrawal(vn.db(), &SimSigner, warm_id)
            .await
            .expect("sign")
            .is_some());
        assert_eq!(vn.withdrawal_status(warm_id).await, "signed");

        let cold = vn.withdraw(&token, WARM_PER_TX + 1, &destination).await;
        cold.ok();
        let cold_id = cold.id();
        assert_eq!(cold.body["status"], "needs_cold");
        let refused = signer::sign_withdrawal(vn.db(), &SimSigner, cold_id).await;
        assert!(
            matches!(refused, Err(ExchangeError::ColdRequired)),
            "{refused:?}"
        );
        assert_eq!(signatures_of(vn.db(), cold_id).await, 0);
        vn.assert_invariants().await;
    }

    /// WAL-5. `chain_balance` one atom off `client_custody`: dirty, withdrawals off, no signature.
    #[tokio::test]
    async fn wal5_dirty_recon_blocks_signing() {
        let vn = setup_vn().await;
        let account = vn.approve_vn_individual("wal5", "001090000231").await;
        let (_, height) = vn.credit_deposit(&account, 100_000).await;
        vn.advance_to(height + FINAL_DEPTH).await;
        assert!(vn.recon(BASE).await.clean);
        let token = vn.session("wal5").await;
        let destination = sim_address();
        vn.screen_clear(&destination).await;
        let reply = vn.withdraw(&token, 1_000, &destination).await;
        reply.ok();
        assert_eq!(reply.body["status"], "approved");

        for source in SOURCES {
            sim::sim_external_spend(vn.db(), source, BASE, &vn.treasury, 1, 1, &block(1))
                .await
                .expect("spend");
        }
        let recon = vn.recon(BASE).await;
        assert!(!recon.clean);
        assert_eq!(recon.chain_gap, -1);
        assert!(!vn.controls(BASE).await.withdrawals_enabled);
        assert_eq!(vn.sign_ready().await, 0);
        assert_eq!(signatures_of(vn.db(), reply.id()).await, 0);
        assert_eq!(vn.attempt_hash(reply.id()).await, None);
        grant_role(vn.db(), vn.staff, vn.staff_b, "reconciliation").await;
        grant_role(vn.db(), vn.staff_b, vn.staff, "reconciliation").await;
        let halt = policy::halt_clear(vn.db(), BASE, vn.staff, vn.staff_b).await;
        assert!(matches!(halt, Err(ExchangeError::ReconHalt)), "{halt:?}");
    }

    /// WAL-7, chain part, and SWP-1. A move from the hot operating address to cold, two staff:
    /// no customer balance changes, and `chain_balance` at final depth equals the one before.
    #[tokio::test]
    async fn swp1_internal_transfer_keeps_balances() {
        let vn = setup_vn().await;
        let account = vn.approve_vn_individual("swp1", "001090000241").await;
        let (_, height) = vn.credit_deposit(&account, 100_000).await;
        vn.advance_to(height + FINAL_DEPTH).await;
        let before = vn.recon(BASE).await;
        assert!(before.clean, "{before:?}");
        assert_eq!(before.chain_gap, 0);
        let available_before = vn.available(account.id, BASE).await;

        let same = transfers::create_wallet_transfer(
            vn.db(),
            BASE,
            &vn.hot,
            &vn.cold,
            1_000,
            vn.staff,
            vn.staff,
        )
        .await;
        assert!(matches!(same, Err(ExchangeError::SelfApproval)), "{same:?}");
        let id = transfers::create_wallet_transfer(
            vn.db(),
            BASE,
            &vn.hot,
            &vn.cold,
            1_000,
            vn.staff,
            vn.staff_b,
        )
        .await
        .expect("transfer");
        vn.tick().await;
        vn.sign_ready().await;
        vn.tick().await;
        let hash: String = sqlx::query_scalar("SELECT tx_hash FROM wallet_transfers WHERE id = $1")
            .bind(id)
            .fetch_one(&vn.db().postgres)
            .await
            .expect("transfer hash");
        let mined = vn.mine_final(&hash).await;
        vn.advance_to(mined + FINAL_DEPTH).await;
        let after = vn.recon(BASE).await;
        assert!(after.clean, "{after:?}");
        assert_eq!(after.chain_balance, before.chain_balance);
        assert_eq!(vn.available(account.id, BASE).await, available_before);
        assert_eq!(vn.transfer_status(&hash).await, None);
        vn.assert_invariants().await;
    }

    /// Reorg of a final withdrawal: reversed, `dead`, withdrawals off, the customer not charged again.
    #[tokio::test]
    async fn reorg_of_final_withdrawal_reverses_and_halts() {
        let vn = setup_vn().await;
        let account = vn
            .approve_vn_individual("reorg-final", "001090000251")
            .await;
        vn.credit_deposit(&account, 100_000).await;
        let token = vn.session("reorg-final").await;
        let (id, hash) = vn.hot_broadcast(&token, 5_000).await;
        let height = vn.mine_final(&hash).await;
        vn.tick().await;
        assert_eq!(vn.withdrawal_status(id).await, "final");

        for source in SOURCES {
            sim::sim_reorg(vn.db(), source, BASE, height, &format!("reorg-{height}"))
                .await
                .expect("reorg");
        }
        vn.tick().await;
        assert_eq!(vn.withdrawal_status(id).await, "dead");
        assert_eq!(vn.balance(account.id, BASE).await, (95_000, 5_000, 0));
        assert_eq!(net_credit(vn.db(), "network_fee", BASE).await, 0);
        assert!(!vn.controls(BASE).await.withdrawals_enabled);
        vn.post(&token, &format!("/api/withdrawals/{id}/cancel"), json!({}))
            .await
            .rejected(409, "WITHDRAWAL_SIGNED");
        vn.assert_invariants().await;
    }

    /// Two participants down: the withdrawal stays `approved` and no signature row is written.
    #[cfg(feature = "mpc-test")]
    #[tokio::test]
    async fn mpc_quorum_loss_keeps_the_withdrawal_approved() {
        use backend::custody::mpc::{test_policy, LocalCluster};
        let vn = setup_vn().await;
        let account = vn.approve_vn_individual("mpc-hold", "001090000271").await;
        vn.credit_deposit(&account, 100_000).await;
        let token = vn.session("mpc-hold").await;
        let destination = sim_address();
        vn.screen_clear(&destination).await;
        let reply = vn.withdraw(&token, 5_000, &destination).await;
        reply.ok();
        let id = reply.id();
        assert_eq!(reply.body["status"], "approved");
        vn.tick().await;
        let cluster = LocalCluster::deal(test_policy(BASE, HOT_PER_TX, HOT_PER_TX * 3, GAS));
        cluster.allow(&destination);
        cluster.stop(1);
        cluster.stop(2);
        let refused = signer::sign_withdrawal(vn.db(), &cluster, id).await;
        assert!(
            matches!(refused, Err(ExchangeError::MpcUnavailable)),
            "{refused:?}"
        );
        assert_eq!(vn.withdrawal_status(id).await, "approved");
        assert_eq!(signatures_of(vn.db(), id).await, 0);
        let audit = cluster.audit_text();
        assert!(audit.contains("quorum"));
        for share in cluster.share_hexes() {
            assert!(!audit.contains(&share), "audit leaked a share");
        }
        vn.assert_invariants().await;
    }

    /// One participant down: one signature, and a second sign returns that same attempt.
    #[cfg(feature = "mpc-test")]
    #[tokio::test]
    async fn mpc_one_node_down_signs_once() {
        use backend::custody::mpc::{test_policy, LocalCluster};
        let vn = setup_vn().await;
        let account = vn.approve_vn_individual("mpc-sign", "001090000281").await;
        vn.credit_deposit(&account, 100_000).await;
        let token = vn.session("mpc-sign").await;
        let destination = sim_address();
        vn.screen_clear(&destination).await;
        let reply = vn.withdraw(&token, 5_000, &destination).await;
        reply.ok();
        let id = reply.id();
        vn.tick().await;
        let cluster = LocalCluster::deal(test_policy(BASE, HOT_PER_TX, HOT_PER_TX * 3, GAS));
        cluster.allow(&destination);
        cluster.stop(1);
        let first = signer::sign_withdrawal(vn.db(), &cluster, id)
            .await
            .expect("sign")
            .expect("attempt");
        let second = signer::sign_withdrawal(vn.db(), &cluster, id)
            .await
            .expect("sign again")
            .expect("attempt");
        assert_eq!(first.attempt_id, second.attempt_id);
        assert_eq!(first.tx_body, second.tx_body);
        assert_eq!(vn.withdrawal_status(id).await, "signed");
        assert_eq!(signatures_of(vn.db(), id).await, 1);
        for share in cluster.share_hexes() {
            assert!(
                !cluster.audit_text().contains(&share),
                "audit leaked a share"
            );
        }
        vn.assert_invariants().await;
    }
}

#[cfg(all(feature = "hot-signer", feature = "mpc-test"))]
#[path = "chains/mod.rs"]
mod chains;
