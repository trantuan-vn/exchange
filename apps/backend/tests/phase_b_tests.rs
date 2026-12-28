//! Phase B closing gates on venue `vn` (spec 02-giai-doan-b.md section 16). Requires Docker for TestDb.
//! Run with: `cargo test -p backend --features test-tools --test phase_b_tests`
//!
//! The venue is process-scoped, so this binary only ever runs as `vn`: every test calls
//! [`ensure_vn_env`] before anything reads `venue::id()`.

use std::path::{Path, PathBuf};
use std::sync::Once;

use backend::db::devices::ua_hash;
use backend::db::fees::NewFeeSchedule;
use backend::db::kyc::NewScreeningResult;
use backend::db::Db;
use backend::engine::command::invariant_rows;
use backend::errors::ExchangeError;
use backend::kyc::{self, applications, documents, PiiKeys};
use backend::ledger::money::{fee, tax, Rounding};
use backend::models::api::{KycApplicationRequest, KycBeneficialOwner, KycIdKind};
use backend::models::domain::{
    Account, AccountStatus, InvestorClass, InvestorScope, Market, MarketStatus, OrderSource,
    PartyKind, Side, Trade,
};
use backend::venue;
use chrono::{Duration, Utc};
use exchange_test_utils::{helpers, TestServer};
use serde_json::{json, Value};
use uuid::Uuid;

const VND: &str = "VND";
const BASE: &str = "BASE";
const OTHER_BASE: &str = "BASE2";
const USER_AGENT: &str = "phase-b-tests/1.0";
const LOCALHOST: &str = "127.0.0.1";
/// Smallest byte string the JPEG magic check accepts.
const JPEG: [u8; 4] = [0xFF, 0xD8, 0xFF, 0xD9];
const VN_INDIVIDUAL_DOCS: [&str; 3] = ["id_front", "id_back", "face"];
const FOREIGN_INDIVIDUAL_DOCS: [&str; 1] = ["passport"];
const ORGANIZATION_DOCS: [&str; 2] = ["registration", "resolution"];

// ============================================================================
// Pure fixtures
// ============================================================================

#[test]
fn mon9_rounding_fixture() {
    // pay=1_000_000, seller fee 10 bps, tax 10 bps ceil → 1000 / 1000 / net 998000
    let pay = 1_000_000u128;
    let seller_fee = fee(pay, 10).unwrap();
    let tax_amount = tax(pay, 10, Rounding::Up).unwrap();
    assert_eq!(seller_fee, 1_000);
    assert_eq!(tax_amount, 1_000);
    assert_eq!(pay - seller_fee - tax_amount, 998_000);

    assert_eq!(fee(1, 10).unwrap(), 0);
    assert_eq!(tax(1, 10, Rounding::Up).unwrap(), 1);

    assert_eq!(fee(10_001, 10).unwrap(), 10);
    assert_eq!(tax(10_001, 10, Rounding::Up).unwrap(), 11);
}

#[test]
fn account_status_labels() {
    assert_eq!(AccountStatus::Draft.as_str(), "draft");
    assert_eq!(AccountStatus::Approved.as_str(), "approved");
    assert_eq!(InvestorScope::ForeignOnly.as_str(), "foreign_only");
    assert_eq!(MarketStatus::PendingNotice.as_str(), "pending_notice");
}

#[test]
fn this_binary_runs_as_vn() {
    ensure_vn_env();
    assert_eq!(venue::id(), venue::VN);
    assert!(venue::require_vn_secrets().is_ok());
}

// ============================================================================
// Environment and fixtures
// ============================================================================

static VN_ENV: Once = Once::new();

/// `VENUE_ID=vn` plus the three secrets the venue requires, set once before the first `venue::id()`.
fn ensure_vn_env() {
    VN_ENV.call_once(|| {
        std::env::set_var("VENUE_ID", venue::VN);
        std::env::set_var("PII_KEY", "11".repeat(32));
        std::env::set_var("PII_HMAC_KEY", "22".repeat(32));
        std::env::set_var(
            "KYC_STORE",
            std::env::temp_dir().join("exchange-kyc-phase-b"),
        );
        std::env::remove_var("TRUST_PROXY");
    });
    assert_eq!(
        venue::id(),
        venue::VN,
        "venue was read before ensure_vn_env"
    );
}

/// Per-test `KYC_STORE` root, removed when the test ends.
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

struct Reply {
    command_id: Uuid,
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

    fn order_id(&self) -> Uuid {
        Uuid::parse_str(self.body["order"]["id"].as_str().expect("order id")).expect("uuid")
    }

    fn trade_ids(&self) -> Vec<Uuid> {
        self.body["trades"]
            .as_array()
            .expect("trades")
            .iter()
            .map(|trade| Uuid::parse_str(trade["id"].as_str().expect("trade id")).expect("uuid"))
            .collect()
    }
}

/// A `vn` server with `VND`(0), `BASE`(0), one staff member, the opening schedule 10/10 bps,
/// a 10 bps round-up tax parameter, and `BASE/VND` `any_verified` trading after its listing notice.
struct Vn {
    server: TestServer,
    client: reqwest::Client,
    keys: PiiKeys,
    store: TempStore,
    staff: Uuid,
    opening_schedule: Uuid,
    market: Market,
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
        .insert_staff_member(venue::VN, "Phase B reviewer", None)
        .await
        .expect("staff");

    let opened = Utc::now() - Duration::hours(1);
    let opening_schedule = db
        .insert_fee_schedule(&NewFeeSchedule {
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
        .expect("opening schedule")
        .id;
    sqlx::query(
        "INSERT INTO tax_parameters (venue_id, withholding_bps, rounding, effective_at) VALUES ('vn', 10, 'up', $1)",
    )
    .bind(Utc::now() - Duration::days(1))
    .execute(&db.postgres)
    .await
    .expect("tax parameter");

    let market = open_market(&db, BASE, InvestorScope::AnyVerified).await;
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .build()
        .expect("client");
    Vn {
        server,
        client,
        keys: kyc::keys().expect("pii keys"),
        store: TempStore::new(),
        staff,
        opening_schedule,
        market,
    }
}

/// `<base>/VND` with tick, lot and minimum 1 and market fee columns at 50 bps, which no schedule uses.
async fn create_vnd_market(db: &Db, base: &str, scope: InvestorScope) -> Market {
    let market = db
        .create_market(
            base.to_string(),
            VND.to_string(),
            1,
            1,
            1,
            50,
            50,
            500,
            Some(scope),
        )
        .await
        .expect("create market");
    assert_eq!(market.status, MarketStatus::PendingNotice);
    assert_eq!(market.venue_id, venue::VN);
    market
}

async fn open_market(db: &Db, base: &str, scope: InvestorScope) -> Market {
    let market = create_vnd_market(db, base, scope).await;
    db.insert_listing_notice(&market.id, &format!("CV-{}", market.id))
        .await
        .expect("listing notice");
    db.set_market_status(&market.id, MarketStatus::Trading)
        .await
        .expect("trading")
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
        full_name: Some("Nguyen Van A".to_string()),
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
        dedicated_account_ref: Some("VCB-0001".to_string()),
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

async fn count(db: &Db, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(&db.postgres)
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"))
}

async fn engine_events_for(db: &Db, command_id: Uuid) -> i64 {
    count(
        db,
        "SELECT COUNT(*) FROM engine_events WHERE command_id = $1",
        command_id,
    )
    .await
}

async fn ledger_lines_of(db: &Db, account_id: Uuid) -> i64 {
    count(
        db,
        "SELECT COUNT(*) FROM ledger_entries WHERE owner_account_id = $1",
        account_id,
    )
    .await
}

impl Vn {
    fn db(&self) -> &Db {
        self.server.db()
    }

    async fn draft(&self, address: &str) -> Account {
        let (account, _) = self
            .db()
            .get_or_create_account(address)
            .await
            .expect("account");
        assert_eq!(account.status, AccountStatus::Draft);
        account
    }

    async fn account(&self, account_id: Uuid) -> Account {
        self.db().get_account(account_id).await.expect("account")
    }

    async fn upload(&self, account_id: Uuid, kinds: &[&str]) -> Vec<Uuid> {
        let mut ids = Vec::with_capacity(kinds.len());
        for kind in kinds {
            let stored = documents::store_document(
                self.db(),
                &self.keys,
                self.store.path(),
                account_id,
                kind,
                &JPEG,
            )
            .await
            .expect("store document");
            ids.push(stored.id);
        }
        ids
    }

    async fn submit(
        &self,
        account_id: Uuid,
        request: &KycApplicationRequest,
    ) -> Result<Uuid, ExchangeError> {
        let account = self.account(account_id).await;
        applications::submit(self.db(), &self.keys, &account, request, Some(LOCALHOST)).await
    }

    async fn screen(&self, application_id: Uuid, outcome: &str) {
        self.db()
            .insert_screening_result(&NewScreeningResult {
                application_id,
                list_name: "test-list",
                list_version: "2026-12",
                outcome,
                decided_by: self.staff,
                notes: None,
            })
            .await
            .expect("screening");
    }

    async fn set_status(&self, account_id: Uuid, status: AccountStatus) {
        self.db()
            .apply_account_status(account_id, status, self.staff, Some("phase b test"))
            .await
            .unwrap_or_else(|error| panic!("apply {status}: {error}"));
    }

    async fn screen_and_approve(&self, account_id: Uuid, application_id: Uuid) -> Account {
        self.screen(application_id, "clear").await;
        self.set_status(account_id, AccountStatus::Approved).await;
        let account = self.account(account_id).await;
        assert_eq!(account.status, AccountStatus::Approved);
        account
    }

    async fn approve_with(
        &self,
        address: &str,
        kinds: &[&str],
        build: impl FnOnce(Vec<Uuid>) -> KycApplicationRequest,
    ) -> Account {
        let account = self.draft(address).await;
        let documents = self.upload(account.id, kinds).await;
        let application_id = self
            .submit(account.id, &build(documents))
            .await
            .expect("submit");
        self.screen_and_approve(account.id, application_id).await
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

    async fn credit(&self, account_id: Uuid, token: &str, amount: u128) {
        self.db()
            .credit_opening(account_id, token, amount)
            .await
            .expect("credit");
    }

    async fn session(&self, address: &str) -> String {
        helpers::open_session(self.db(), address)
            .await
            .expect("session")
            .token
    }

    async fn balance(&self, account_id: Uuid, token: &str) -> (u128, u128) {
        match self.db().get_balance(account_id, token).await {
            Ok(balance) => (balance.available, balance.locked),
            Err(_) => (0, 0),
        }
    }

    async fn send_trade(&self, token: &str, command_id: Uuid, body: Value) -> Reply {
        let response = self
            .client
            .post(self.server.url("/api/trade"))
            .bearer_auth(token)
            .json(&body)
            .send()
            .await
            .expect("trade request");
        let status = response.status().as_u16();
        let body = response.json().await.unwrap_or(Value::Null);
        Reply {
            command_id,
            status,
            body,
        }
    }

    async fn place(
        &self,
        token: &str,
        market_id: &str,
        side: Side,
        price: u128,
        size: u128,
    ) -> Reply {
        let command_id = Uuid::new_v4();
        let body = json!({
            "type": "place_order",
            "command_id": command_id,
            "market_id": market_id,
            "side": side,
            "order_type": "limit",
            "price": price.to_string(),
            "size": size.to_string(),
        });
        self.send_trade(token, command_id, body).await
    }

    async fn cancel(&self, token: &str, order_id: Uuid) -> Reply {
        let command_id = Uuid::new_v4();
        let body =
            json!({ "type": "cancel_order", "command_id": command_id, "order_id": order_id });
        self.send_trade(token, command_id, body).await
    }

    /// Rejected before `received`: no journal row and no ledger line for the account.
    async fn assert_refused_before_journal(
        &self,
        reply: &Reply,
        account_id: Uuid,
        lines_before: i64,
    ) {
        assert_eq!(
            engine_events_for(self.db(), reply.command_id).await,
            0,
            "{}",
            reply.body
        );
        assert_eq!(ledger_lines_of(self.db(), account_id).await, lines_before);
    }

    async fn assert_invariants(&self) {
        let rows = invariant_rows(self.db()).await.expect("invariants");
        assert!(rows.is_empty(), "ledger invariants: {rows:?}");
    }
}

// ============================================================================
// KYC
// ============================================================================

/// KYC-1. A draft account is refused before the journal: no engine_events, no ledger, no order.
#[tokio::test]
async fn kyc1_draft_account_cannot_place() {
    let vn = setup_vn().await;
    let account = vn.draft("kyc1-draft").await;
    vn.credit(account.id, VND, 10_000_000).await;
    let token = vn.session("kyc1-draft").await;
    let lines = ledger_lines_of(vn.db(), account.id).await;

    let reply = vn
        .place(&token, &vn.market.id, Side::Buy, 10_000, 100)
        .await;
    reply.rejected(403, "ACCOUNT_NOT_APPROVED");
    vn.assert_refused_before_journal(&reply, account.id, lines)
        .await;
    assert_eq!(
        count(
            vn.db(),
            "SELECT COUNT(*) FROM orders WHERE account_id = $1",
            account.id
        )
        .await,
        0
    );
    assert_eq!(vn.balance(account.id, VND).await, (10_000_000, 0));
}

/// KYC-2. `in_review`, `restricted`, `suspended`, `closed` are refused the same way.
/// A suspended account still cancels an order it opened while approved.
#[tokio::test]
async fn kyc2_unapproved_statuses_cannot_place_and_suspended_can_cancel() {
    let vn = setup_vn().await;

    let pending = vn.draft("kyc2-pending").await;
    let docs = vn.upload(pending.id, &VN_INDIVIDUAL_DOCS).await;
    vn.submit(pending.id, &vn_individual_request("079200000001", docs))
        .await
        .expect("submit");
    assert_eq!(vn.account(pending.id).await.status, AccountStatus::InReview);

    let restricted = vn
        .approve_vn_individual("kyc2-restricted", "079200000002")
        .await;
    vn.set_status(restricted.id, AccountStatus::Restricted)
        .await;
    let closed = vn
        .approve_vn_individual("kyc2-closed", "079200000003")
        .await;
    vn.set_status(closed.id, AccountStatus::Closed).await;

    let suspended = vn
        .approve_vn_individual("kyc2-suspended", "079200000004")
        .await;
    vn.credit(suspended.id, VND, 5_000_000).await;
    let suspended_token = vn.session("kyc2-suspended").await;
    let open = vn
        .place(&suspended_token, &vn.market.id, Side::Buy, 10_000, 100)
        .await;
    open.ok();
    let open_order = open.order_id();
    assert_eq!(vn.balance(suspended.id, VND).await, (4_000_000, 1_000_000));
    vn.set_status(suspended.id, AccountStatus::Suspended).await;

    for (address, account, status) in [
        ("kyc2-pending", pending.id, AccountStatus::InReview),
        ("kyc2-restricted", restricted.id, AccountStatus::Restricted),
        ("kyc2-closed", closed.id, AccountStatus::Closed),
        ("kyc2-suspended", suspended.id, AccountStatus::Suspended),
    ] {
        assert_eq!(vn.account(account).await.status, status);
        vn.credit(account, VND, 1_000_000).await;
        let token = vn.session(address).await;
        let lines = ledger_lines_of(vn.db(), account).await;
        let reply = vn.place(&token, &vn.market.id, Side::Buy, 10_000, 10).await;
        reply.rejected(403, "ACCOUNT_NOT_APPROVED");
        vn.assert_refused_before_journal(&reply, account, lines)
            .await;
    }

    vn.cancel(&suspended_token, open_order).await.ok();
    assert_eq!(vn.balance(suspended.id, VND).await, (6_000_000, 0));
    let order = vn
        .db()
        .find_order(open_order)
        .await
        .expect("order")
        .expect("row");
    assert_eq!(
        order.status,
        backend::models::domain::OrderStatus::Cancelled
    );
    vn.assert_invariants().await;
}

/// KYC-3. An approved Vietnamese individual places a limit order on an `any_verified` market.
#[tokio::test]
async fn kyc3_approved_vn_individual_places_on_any_verified() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("kyc3-buyer", "079300000001").await;
    assert_eq!(account.investor_class, Some(InvestorClass::Domestic));
    assert!(account.party_id.is_some());
    assert_eq!(
        vn.db()
            .account_match_keys(account.id)
            .await
            .expect("keys")
            .len(),
        1
    );

    vn.credit(account.id, VND, 2_000_000).await;
    let token = vn.session("kyc3-buyer").await;
    let reply = vn
        .place(&token, &vn.market.id, Side::Buy, 10_000, 100)
        .await;
    reply.ok();
    assert_eq!(reply.body["order"]["status"], "pending");
    assert_eq!(vn.balance(account.id, VND).await, (1_000_000, 1_000_000));
    vn.assert_invariants().await;
}

/// KYC-4. Missing face photo is `KYC_INCOMPLETE` and stays draft; a full set goes to `in_review`;
/// approval without screening is `SCREENING_REQUIRED`; a reviewer deciding their own account is `SELF_APPROVAL`.
#[tokio::test]
async fn kyc4_submission_and_approval_rules() {
    let vn = setup_vn().await;
    let account = vn.draft("kyc4-applicant").await;
    let token = vn.session("kyc4-applicant").await;

    let view = vn
        .client
        .get(vn.server.url("/api/kyc/application"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("view");
    assert_eq!(view.status(), 200);
    let view: Value = view.json().await.expect("view json");
    assert_eq!(view["status"], "draft");
    assert!(view["application_id"].is_null());

    let mut docs = vn.upload(account.id, &["id_front", "id_back"]).await;
    let missing_face = vn
        .submit(
            account.id,
            &vn_individual_request("079400000001", docs.clone()),
        )
        .await;
    assert!(
        matches!(missing_face, Err(ExchangeError::KycIncomplete)),
        "{missing_face:?}"
    );
    assert_eq!(vn.account(account.id).await.status, AccountStatus::Draft);
    assert_eq!(
        count(
            vn.db(),
            "SELECT COUNT(*) FROM kyc_applications WHERE account_id = $1",
            account.id
        )
        .await,
        0
    );
    assert_eq!(
        count(
            vn.db(),
            "SELECT COUNT(*) FROM parties WHERE account_id = $1",
            account.id
        )
        .await,
        0
    );
    assert_eq!(
        vn.db()
            .unattached_kyc_documents(account.id)
            .await
            .expect("docs")
            .len(),
        2
    );

    docs.extend(vn.upload(account.id, &["face"]).await);
    let application_id = vn
        .submit(
            account.id,
            &vn_individual_request("079400000001", docs.clone()),
        )
        .await
        .expect("full submit");
    assert_eq!(vn.account(account.id).await.status, AccountStatus::InReview);
    let again = vn
        .submit(account.id, &vn_individual_request("079400000001", docs))
        .await;
    assert!(
        matches!(again, Err(ExchangeError::ApplicationPending)),
        "{again:?}"
    );

    let unscreened = vn
        .db()
        .apply_account_status(account.id, AccountStatus::Approved, vn.staff, None)
        .await;
    assert!(
        matches!(unscreened, Err(ExchangeError::ScreeningRequired)),
        "{unscreened:?}"
    );
    assert_eq!(vn.account(account.id).await.status, AccountStatus::InReview);

    vn.screen(application_id, "clear").await;
    let self_reviewer = vn
        .db()
        .insert_staff_member(venue::VN, "Reviewer with own account", Some(account.id))
        .await
        .expect("self staff");
    let own = vn
        .db()
        .apply_account_status(account.id, AccountStatus::Approved, self_reviewer, None)
        .await;
    assert!(matches!(own, Err(ExchangeError::SelfApproval)), "{own:?}");
    assert_eq!(vn.account(account.id).await.status, AccountStatus::InReview);

    vn.set_status(account.id, AccountStatus::Approved).await;
    assert_eq!(vn.account(account.id).await.status, AccountStatus::Approved);
}

/// KYC-5. A second application with the same national id is `DUPLICATE_IDENTITY` without leaking
/// the first account; neither ciphertext nor the `kyc_submitted` audit detail holds the 12 digits.
#[tokio::test]
async fn kyc5_duplicate_identity_and_no_plaintext_id_at_rest() {
    let vn = setup_vn().await;
    let national_id = "079123456789";
    let first = vn.approve_vn_individual("kyc5-first", national_id).await;

    let second = vn.draft("kyc5-second").await;
    let docs = vn.upload(second.id, &VN_INDIVIDUAL_DOCS).await;
    let token = vn.session("kyc5-second").await;
    let response = vn
        .client
        .post(vn.server.url("/api/kyc/applications"))
        .bearer_auth(&token)
        .json(&vn_individual_request("0791 2345 6789", docs))
        .send()
        .await
        .expect("submit");
    assert_eq!(response.status(), 409);
    let text = response.text().await.expect("body");
    let body: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(body["code"], "DUPLICATE_IDENTITY");
    assert!(!text.contains(&first.id.to_string()), "{text}");
    assert_eq!(vn.account(second.id).await.status, AccountStatus::Draft);
    assert_eq!(
        vn.db()
            .unattached_kyc_documents(second.id)
            .await
            .expect("docs")
            .len(),
        3
    );

    let digits = national_id.as_bytes();
    let ciphertexts: Vec<Vec<u8>> = sqlx::query_scalar("SELECT ciphertext FROM party_attributes")
        .fetch_all(&vn.db().postgres)
        .await
        .expect("ciphertexts");
    assert!(!ciphertexts.is_empty());
    for ciphertext in &ciphertexts {
        assert!(!ciphertext
            .windows(digits.len())
            .any(|window| window == digits));
    }
    let details: Vec<String> = sqlx::query_scalar("SELECT detail::TEXT FROM audit_log")
        .fetch_all(&vn.db().postgres)
        .await
        .expect("audit");
    let submitted: Vec<String> =
        sqlx::query_scalar("SELECT detail::TEXT FROM audit_log WHERE action = 'kyc_submitted'")
            .fetch_all(&vn.db().postgres)
            .await
            .expect("kyc_submitted");
    assert_eq!(submitted.len(), 1);
    for detail in details.iter().chain(&submitted) {
        assert!(!detail.contains(national_id), "{detail}");
    }
}

// ============================================================================
// Markets
// ============================================================================

/// MKT-1. A non-VND quote on `vn` is refused by `create_market` and by a direct INSERT;
/// the same pair is still accepted for `internal`.
#[tokio::test]
async fn mkt1_vn_markets_must_quote_vnd() {
    let vn = setup_vn().await;
    let db = vn.db();
    db.create_token("USDC".to_string(), 6, "USD Coin".to_string())
        .await
        .expect("USDC");

    let created = db
        .create_market(
            BASE.to_string(),
            "USDC".to_string(),
            1,
            1,
            1,
            10,
            10,
            500,
            Some(InvestorScope::AnyVerified),
        )
        .await;
    assert!(
        matches!(created, Err(ExchangeError::QuoteNotVnd)),
        "{created:?}"
    );
    let no_scope = db
        .create_market(
            OTHER_BASE.to_string(),
            VND.to_string(),
            1,
            1,
            1,
            10,
            10,
            500,
            None,
        )
        .await;
    assert!(
        matches!(no_scope, Err(ExchangeError::InvalidParameter { .. })),
        "{no_scope:?}"
    );

    let raw = insert_usdc_market(db, venue::VN)
        .await
        .map_err(ExchangeError::from_raised);
    assert!(matches!(raw, Err(ExchangeError::QuoteNotVnd)), "{raw:?}");
    assert_eq!(usdc_market_rows(db).await, 0);

    insert_usdc_market(db, venue::INTERNAL)
        .await
        .expect("internal keeps non-VND quotes");
    assert_eq!(usdc_market_rows(db).await, 1);
    assert!(
        db.get_market("BASE/USDC").await.is_err(),
        "the vn process must not see internal markets"
    );
}

async fn insert_usdc_market(
    db: &Db,
    venue_id: &str,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO markets (
            id, base_ticker, quote_ticker, tick_size, lot_size, min_size,
            maker_fee_bps, taker_fee_bps, max_slippage_bps, venue_id, investor_scope, status
        )
        VALUES ('BASE/USDC', 'BASE', 'USDC', 1, 1, 1, 10, 10, 500, $1, 'any_verified', 'trading')
        "#,
    )
    .bind(venue_id)
    .execute(&db.postgres)
    .await
}

async fn usdc_market_rows(db: &Db) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM markets WHERE id = 'BASE/USDC'")
        .fetch_one(&db.postgres)
        .await
        .expect("count")
}

/// MKT-2. A market quoting `VND` with `decimals = 2` is refused; with `decimals = 0` it is accepted.
#[tokio::test]
async fn mkt2_vnd_must_have_zero_decimals() {
    ensure_vn_env();
    let server = TestServer::start().await.expect("server");
    let db = server.db();
    db.create_token(BASE.to_string(), 0, "Base Token".to_string())
        .await
        .expect("BASE");
    db.create_token(VND.to_string(), 2, "Vietnamese Dong".to_string())
        .await
        .expect("VND(2)");

    let refused = db
        .create_market(
            BASE.to_string(),
            VND.to_string(),
            1,
            1,
            1,
            10,
            10,
            500,
            Some(InvestorScope::AnyVerified),
        )
        .await;
    assert!(
        matches!(refused, Err(ExchangeError::QuoteNotVnd)),
        "{refused:?}"
    );
    assert!(db.list_markets().await.expect("markets").is_empty());

    db.create_token(VND.to_string(), 0, "Vietnamese Dong".to_string())
        .await
        .expect("VND(0)");
    let market = create_vnd_market(db, BASE, InvestorScope::AnyVerified).await;
    assert_eq!(market.quote_ticker, VND);
}

/// MKT-3. `pending_notice` refuses new orders; with a listing notice and `trading` orders are taken;
/// `halt` refuses new orders while the resting one stays booked and locked, and can still be cancelled.
#[tokio::test]
async fn mkt3_market_status_gates_new_orders() {
    let vn = setup_vn().await;
    vn.db()
        .create_token(OTHER_BASE.to_string(), 0, "Second Base".to_string())
        .await
        .expect("BASE2");
    let market = create_vnd_market(vn.db(), OTHER_BASE, InvestorScope::AnyVerified).await;

    let account = vn.approve_vn_individual("mkt3-buyer", "079500000001").await;
    vn.credit(account.id, VND, 5_000_000).await;
    let token = vn.session("mkt3-buyer").await;

    let lines = ledger_lines_of(vn.db(), account.id).await;
    let pending = vn.place(&token, &market.id, Side::Buy, 10_000, 100).await;
    pending.rejected(400, "MARKET_NOT_TRADING");
    vn.assert_refused_before_journal(&pending, account.id, lines)
        .await;

    let early = vn
        .db()
        .set_market_status(&market.id, MarketStatus::Trading)
        .await;
    assert!(
        matches!(early, Err(ExchangeError::InvalidParameter { .. })),
        "{early:?}"
    );
    let notice = vn
        .db()
        .insert_listing_notice(&market.id, "CV-2026-001")
        .await
        .expect("notice");
    let trading = vn
        .db()
        .set_market_status(&market.id, MarketStatus::Trading)
        .await
        .expect("trading");
    assert_eq!(trading.listing_notice_id, Some(notice));

    let resting = vn.place(&token, &market.id, Side::Buy, 10_000, 100).await;
    resting.ok();
    let resting_id = resting.order_id();
    assert_eq!(vn.balance(account.id, VND).await, (4_000_000, 1_000_000));

    vn.db()
        .set_market_status(&market.id, MarketStatus::Halt)
        .await
        .expect("halt");
    let lines = ledger_lines_of(vn.db(), account.id).await;
    let halted = vn.place(&token, &market.id, Side::Buy, 10_000, 10).await;
    halted.rejected(400, "MARKET_NOT_TRADING");
    vn.assert_refused_before_journal(&halted, account.id, lines)
        .await;
    let order = vn
        .db()
        .find_order(resting_id)
        .await
        .expect("order")
        .expect("row");
    assert_eq!(order.status, backend::models::domain::OrderStatus::Pending);
    assert_eq!(vn.balance(account.id, VND).await, (4_000_000, 1_000_000));

    vn.cancel(&token, resting_id).await.ok();
    assert_eq!(vn.balance(account.id, VND).await, (5_000_000, 0));
    vn.assert_invariants().await;
}

/// ISO-5. Domestic investors are refused on `foreign_only` with no ledger line; a foreign investor places.
#[tokio::test]
async fn iso5_foreign_only_admits_only_foreign_investors() {
    let vn = setup_vn().await;
    vn.db()
        .create_token(OTHER_BASE.to_string(), 0, "Foreign Only".to_string())
        .await
        .expect("BASE2");
    let market = open_market(vn.db(), OTHER_BASE, InvestorScope::ForeignOnly).await;

    let individual = vn.approve_vn_individual("iso5-vn", "079600000001").await;
    let organization = vn
        .approve_vn_organization("iso5-org", "0106000001", "079600000099")
        .await;
    for (address, account) in [("iso5-vn", &individual), ("iso5-org", &organization)] {
        assert_eq!(account.investor_class, Some(InvestorClass::Domestic));
        vn.credit(account.id, VND, 2_000_000).await;
        let token = vn.session(address).await;
        let lines = ledger_lines_of(vn.db(), account.id).await;
        let reply = vn.place(&token, &market.id, Side::Buy, 10_000, 100).await;
        reply.rejected(403, "INVESTOR_SCOPE");
        vn.assert_refused_before_journal(&reply, account.id, lines)
            .await;
        assert_eq!(vn.balance(account.id, VND).await, (2_000_000, 0));
    }

    let foreign = vn
        .approve_foreign_individual("iso5-foreign", "B1234567")
        .await;
    assert_eq!(foreign.investor_class, Some(InvestorClass::Foreign));
    vn.credit(foreign.id, VND, 2_000_000).await;
    let token = vn.session("iso5-foreign").await;
    vn.place(&token, &market.id, Side::Buy, 10_000, 100)
        .await
        .ok();
    assert_eq!(vn.balance(foreign.id, VND).await, (1_000_000, 1_000_000));
    vn.assert_invariants().await;
}

// ============================================================================
// Tax
// ============================================================================

struct SliceRow {
    quote_amount: u128,
    buyer_fee: u128,
    seller_fee: u128,
    tax_amount: u128,
    fee_schedule_id: Option<Uuid>,
}

async fn slice(db: &Db, trade_id: Uuid) -> SliceRow {
    let (quote_amount, buyer_fee, seller_fee, tax_amount, fee_schedule_id): (String, String, String, String, Option<Uuid>) =
        sqlx::query_as(
            "SELECT quote_amount::TEXT, buyer_fee::TEXT, seller_fee::TEXT, tax_amount::TEXT, fee_schedule_id \
             FROM trades WHERE id = $1",
        )
        .bind(trade_id)
        .fetch_one(&db.postgres)
        .await
        .expect("trade");
    SliceRow {
        quote_amount: quote_amount.parse().unwrap(),
        buyer_fee: buyer_fee.parse().unwrap(),
        seller_fee: seller_fee.parse().unwrap(),
        tax_amount: tax_amount.parse().unwrap(),
        fee_schedule_id,
    }
}

/// `(role, account_id, fee_amount, tax_amount)` ordered buyer then seller.
async fn statement_of(db: &Db, trade_id: Uuid) -> Vec<(String, Uuid, u128, u128)> {
    let rows: Vec<(String, Uuid, String, String)> = sqlx::query_as(
        "SELECT role, account_id, fee_amount::TEXT, tax_amount::TEXT FROM statement_lines WHERE trade_id = $1 ORDER BY role",
    )
    .bind(trade_id)
    .fetch_all(&db.postgres)
    .await
    .expect("statement");
    rows.into_iter()
        .map(|(role, account, fee_amount, tax_amount)| {
            (
                role,
                account,
                fee_amount.parse().unwrap(),
                tax_amount.parse().unwrap(),
            )
        })
        .collect()
}

/// `(rows, sum)` of `tax_withholdings` for a trade.
async fn withholding_of(db: &Db, trade_id: Uuid) -> (i64, u128) {
    let (rows, sum): (i64, String) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(tax_amount), 0)::TEXT FROM tax_withholdings WHERE trade_id = $1",
    )
    .bind(trade_id)
    .fetch_one(&db.postgres)
    .await
    .expect("withholding");
    (rows, sum.parse().unwrap())
}

/// `(rows, credit)` of `tax` ledger lines for a trade.
async fn tax_lines_of(db: &Db, trade_id: Uuid) -> (i64, u128) {
    let (rows, sum): (i64, String) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(credit), 0)::TEXT FROM ledger_entries \
         WHERE trade_id = $1 AND account = 'tax' AND business_code = 'tax_withholding'",
    )
    .bind(trade_id)
    .fetch_one(&db.postgres)
    .await
    .expect("tax lines");
    (rows, sum.parse().unwrap())
}

/// MON-9. The three `pay` fixtures of spec 10.3: per-slice tax rounds up, one `tax_withholding` line
/// and one seller statement line per slice; the buyer's line has `tax_amount = 0`.
#[tokio::test]
async fn mon9_seller_withholding_per_slice() {
    let vn = setup_vn().await;
    let seller = vn
        .approve_vn_individual("mon9-seller", "079700000001")
        .await;
    let buyer = vn.approve_vn_individual("mon9-buyer", "079700000002").await;
    vn.credit(seller.id, BASE, 1_000).await;
    vn.credit(buyer.id, VND, 10_000_000).await;
    let seller_token = vn.session("mon9-seller").await;
    let buyer_token = vn.session("mon9-buyer").await;
    let seller_before = vn.balance(seller.id, VND).await.0;

    // (price, size, seller fee, tax, seller receives)
    let fixtures = [
        (10_000u128, 100u128, 1_000u128, 1_000u128, 998_000u128),
        (1, 1, 0, 1, 0),
        (10_001, 1, 10, 11, 9_980),
    ];
    let mut received = 0u128;
    for (price, size, seller_fee, tax_amount, net) in fixtures {
        vn.place(&seller_token, &vn.market.id, Side::Sell, price, size)
            .await
            .ok();
        let take = vn
            .place(&buyer_token, &vn.market.id, Side::Buy, price, size)
            .await;
        take.ok();
        let trades = take.trade_ids();
        assert_eq!(trades.len(), 1, "{}", take.body);
        let trade_id = trades[0];

        let row = slice(vn.db(), trade_id).await;
        assert_eq!(row.quote_amount, price * size);
        assert_eq!(row.buyer_fee, 0);
        assert_eq!(row.seller_fee, seller_fee, "pay {}", price * size);
        assert_eq!(row.tax_amount, tax_amount, "pay {}", price * size);
        assert_eq!(row.fee_schedule_id, Some(vn.opening_schedule));

        assert_eq!(withholding_of(vn.db(), trade_id).await, (1, tax_amount));
        assert_eq!(tax_lines_of(vn.db(), trade_id).await, (1, tax_amount));
        let fee_lines = count(
            vn.db(),
            "SELECT COUNT(*) FROM ledger_entries WHERE trade_id = $1 AND business_code = 'trade_quote_fee'",
            trade_id,
        )
        .await;
        assert_eq!(
            fee_lines,
            i64::from(seller_fee > 0),
            "a zero seller fee writes no fee line"
        );
        assert_eq!(
            statement_of(vn.db(), trade_id).await,
            vec![
                ("buyer".to_string(), buyer.id, 0, 0),
                ("seller".to_string(), seller.id, seller_fee, tax_amount),
            ]
        );
        received += net;
    }

    assert_eq!(vn.balance(seller.id, VND).await.0 - seller_before, received);
    assert_eq!(
        count(
            vn.db(),
            "SELECT COUNT(*) FROM tax_withholdings WHERE seller_account_id = $1",
            buyer.id
        )
        .await,
        0
    );
    vn.assert_invariants().await;
}

/// TAX-ORG. A Vietnamese organization buys a slice and sells the same size: the sale has no tax line
/// and no withholding, one disposal against the lot, and a seller statement with `tax_amount = 0`.
#[tokio::test]
async fn tax_org_sale_uses_cost_basis() {
    let vn = setup_vn().await;
    let org = vn
        .approve_vn_organization("tax-org", "0107000001", "079800000099")
        .await;
    let seller = vn
        .approve_vn_individual("tax-org-seller", "079800000001")
        .await;
    let buyer = vn
        .approve_vn_individual("tax-org-buyer", "079800000002")
        .await;
    vn.credit(org.id, VND, 5_000_000).await;
    vn.credit(seller.id, BASE, 100).await;
    vn.credit(buyer.id, VND, 5_000_000).await;
    let org_token = vn.session("tax-org").await;

    vn.place(
        &vn.session("tax-org-seller").await,
        &vn.market.id,
        Side::Sell,
        10_000,
        100,
    )
    .await
    .ok();
    let bought = vn
        .place(&org_token, &vn.market.id, Side::Buy, 10_000, 100)
        .await;
    bought.ok();
    let buy_trade = bought.trade_ids()[0];
    let buy_pay = slice(vn.db(), buy_trade).await.quote_amount;
    assert_eq!(buy_pay, 1_000_000);

    let (lot_id, original_size, original_cost): (Uuid, String, String) = sqlx::query_as(
        "SELECT id, original_size::TEXT, original_cost_quote::TEXT FROM tax_lots WHERE opened_by_trade_id = $1",
    )
    .bind(buy_trade)
    .fetch_one(&vn.db().postgres)
    .await
    .expect("lot");
    assert_eq!(original_size, "100");
    assert_eq!(original_cost, "1000000");

    vn.place(
        &vn.session("tax-org-buyer").await,
        &vn.market.id,
        Side::Buy,
        12_000,
        100,
    )
    .await
    .ok();
    let sold = vn
        .place(&org_token, &vn.market.id, Side::Sell, 12_000, 100)
        .await;
    sold.ok();
    let sell_trade = sold.trade_ids()[0];
    let sale = slice(vn.db(), sell_trade).await;
    assert_eq!(sale.quote_amount, 1_200_000);
    assert_eq!(sale.seller_fee, 1_200);
    assert_eq!(sale.tax_amount, 0);

    assert_eq!(withholding_of(vn.db(), sell_trade).await, (0, 0));
    assert_eq!(tax_lines_of(vn.db(), sell_trade).await, (0, 0));
    let disposals: Vec<(Option<Uuid>, String, Option<String>, String)> = sqlx::query_as(
        "SELECT open_lot_id, size::TEXT, cost_quote::TEXT, proceeds_quote::TEXT FROM tax_lot_disposals WHERE trade_id = $1",
    )
    .bind(sell_trade)
    .fetch_all(&vn.db().postgres)
    .await
    .expect("disposals");
    assert_eq!(
        disposals,
        vec![(
            Some(lot_id),
            "100".to_string(),
            Some(buy_pay.to_string()),
            (sale.quote_amount - sale.seller_fee).to_string()
        )]
    );
    let remaining: String =
        sqlx::query_scalar("SELECT size_remaining::TEXT FROM tax_lots WHERE id = $1")
            .bind(lot_id)
            .fetch_one(&vn.db().postgres)
            .await
            .expect("remaining");
    assert_eq!(remaining, "0");

    let statement = statement_of(vn.db(), sell_trade).await;
    assert_eq!(statement[1], ("seller".to_string(), org.id, 1_200, 0));
    vn.assert_invariants().await;
}

/// TAX-NONE. A buy by an individual creates no withholding (seller here is a Vietnamese organization,
/// whose sale without lots records a disposal with no cost).
#[tokio::test]
async fn tax_none_individual_buy_has_no_withholding() {
    let vn = setup_vn().await;
    let org = vn
        .approve_vn_organization("tax-none-org", "0108000001", "079900000099")
        .await;
    let buyer = vn
        .approve_vn_individual("tax-none-buyer", "079900000001")
        .await;
    vn.credit(org.id, BASE, 100).await;
    vn.credit(buyer.id, VND, 2_000_000).await;

    vn.place(
        &vn.session("tax-none-org").await,
        &vn.market.id,
        Side::Sell,
        10_000,
        100,
    )
    .await
    .ok();
    let bought = vn
        .place(
            &vn.session("tax-none-buyer").await,
            &vn.market.id,
            Side::Buy,
            10_000,
            100,
        )
        .await;
    bought.ok();
    let trade_id = bought.trade_ids()[0];

    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM tax_withholdings")
            .fetch_one(&vn.db().postgres)
            .await
            .unwrap(),
        0
    );
    assert_eq!(tax_lines_of(vn.db(), trade_id).await, (0, 0));
    assert_eq!(slice(vn.db(), trade_id).await.tax_amount, 0);
    let statement = statement_of(vn.db(), trade_id).await;
    assert_eq!(statement[0], ("buyer".to_string(), buyer.id, 0, 0));
    assert_eq!(statement[1].3, 0);
    let uncosted = count(
        vn.db(),
        "SELECT COUNT(*) FROM tax_lot_disposals WHERE trade_id = $1 AND open_lot_id IS NULL AND cost_quote IS NULL",
        trade_id,
    )
    .await;
    assert_eq!(uncosted, 1);
    vn.assert_invariants().await;
}

// ============================================================================
// Fees
// ============================================================================

fn schedule(
    vn: &Vn,
    market_id: Option<&str>,
    bps: (i32, i32),
    announced_at: chrono::DateTime<Utc>,
    effective_at: chrono::DateTime<Utc>,
) -> NewFeeSchedule {
    NewFeeSchedule {
        venue_id: venue::VN.to_string(),
        market_id: market_id.map(str::to_string),
        maker_fee_bps: bps.0,
        taker_fee_bps: bps.1,
        vat_bps: 0,
        announced_at,
        effective_at,
        opening: false,
        created_by: vn.staff,
    }
}

async fn get_fees(vn: &Vn, market_id: &str) -> Value {
    let response = vn
        .client
        .get(vn.server.url("/api/fees"))
        .query(&[("market_id", market_id)])
        .send()
        .await
        .expect("fees");
    assert_eq!(response.status(), 200);
    response.json().await.expect("fees json")
}

/// FEE-1. A non-opening row needs 30 days' notice; the published route lists it as upcoming
/// before its effective time and as current once that time has passed.
#[tokio::test]
async fn fee1_thirty_day_notice_and_publication() {
    let vn = setup_vn().await;
    let db = vn.db();
    let market_id = vn.market.id.as_str();
    let announced = Utc::now() - Duration::minutes(1);

    let short = db
        .insert_fee_schedule(&schedule(
            &vn,
            Some(market_id),
            (20, 20),
            announced,
            announced + Duration::days(30) - Duration::seconds(1),
        ))
        .await;
    assert!(short.is_err(), "{short:?}");
    let second_opening = db
        .insert_fee_schedule(&NewFeeSchedule {
            opening: true,
            market_id: None,
            ..schedule(&vn, None, (5, 5), announced, announced)
        })
        .await;
    assert!(second_opening.is_err(), "one opening row per venue");

    let upcoming = db
        .insert_fee_schedule(&schedule(
            &vn,
            Some(market_id),
            (20, 25),
            announced,
            announced + Duration::days(30),
        ))
        .await
        .expect("exactly 30 days is enough");
    let listed = db
        .list_upcoming_fee_schedules(venue::VN, Some(market_id), Utc::now())
        .await
        .expect("upcoming");
    assert_eq!(
        listed.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![upcoming.id]
    );

    let fees = get_fees(&vn, market_id).await;
    assert_eq!(fees["current"]["id"], vn.opening_schedule.to_string());
    assert_eq!(fees["upcoming"][0]["id"], upcoming.id.to_string());
    assert_eq!(fees["upcoming"][0]["maker_fee_bps"], "20");
    assert_eq!(fees["upcoming"][0]["taker_fee_bps"], "25");

    let past_announced = Utc::now() - Duration::days(40);
    let in_force = db
        .insert_fee_schedule(&schedule(
            &vn,
            Some(market_id),
            (15, 15),
            past_announced,
            past_announced + Duration::days(30),
        ))
        .await
        .expect("past schedule");
    let fees = get_fees(&vn, market_id).await;
    assert_eq!(fees["current"]["id"], in_force.id.to_string());
    assert_eq!(fees["current"]["maker_fee_bps"], "15");
    assert_eq!(fees["upcoming"].as_array().expect("upcoming").len(), 1);
}

/// FEE-2. With two schedules in force the slice uses the later one, not the `markets` fee columns.
#[tokio::test]
async fn fee2_slice_uses_latest_schedule_not_market_columns() {
    let vn = setup_vn().await;
    let market_id = vn.market.id.as_str();
    assert_eq!(vn.market.maker_fee_bps, 50);
    let early = Utc::now() - Duration::days(90);
    vn.db()
        .insert_fee_schedule(&schedule(
            &vn,
            Some(market_id),
            (15, 25),
            early,
            early + Duration::days(30),
        ))
        .await
        .expect("earlier schedule");
    let late = Utc::now() - Duration::days(40);
    let latest = vn
        .db()
        .insert_fee_schedule(&schedule(
            &vn,
            Some(market_id),
            (20, 30),
            late,
            late + Duration::days(35),
        ))
        .await
        .expect("later schedule");

    let seller = vn
        .approve_vn_individual("fee2-seller", "071000000001")
        .await;
    let buyer = vn.approve_vn_individual("fee2-buyer", "071000000002").await;
    vn.credit(seller.id, BASE, 10_000).await;
    vn.credit(buyer.id, VND, 2_000_000).await;
    let ask = vn
        .place(
            &vn.session("fee2-seller").await,
            market_id,
            Side::Sell,
            100,
            10_000,
        )
        .await;
    ask.ok();
    let bid = vn
        .place(
            &vn.session("fee2-buyer").await,
            market_id,
            Side::Buy,
            100,
            10_000,
        )
        .await;
    bid.ok();
    let trade_id = bid.trade_ids()[0];

    let (schedule_id, maker_bps, taker_bps): (Option<Uuid>, i32, i32) = sqlx::query_as(
        "SELECT fee_schedule_id, maker_fee_bps_applied, taker_fee_bps_applied FROM trades WHERE id = $1",
    )
    .bind(trade_id)
    .fetch_one(&vn.db().postgres)
    .await
    .expect("trade");
    assert_eq!(
        (schedule_id, maker_bps, taker_bps),
        (Some(latest.id), 20, 30)
    );
    let row = slice(vn.db(), trade_id).await;
    assert_eq!(row.quote_amount, 1_000_000);
    assert_eq!(row.seller_fee, 2_000, "maker 20 bps on pay");
    assert_eq!(row.buyer_fee, 30, "taker 30 bps on size");
    for order_id in [ask.order_id(), bid.order_id()] {
        let on_order: Option<Uuid> =
            sqlx::query_scalar("SELECT fee_schedule_id FROM orders WHERE id = $1")
                .bind(order_id)
                .fetch_one(&vn.db().postgres)
                .await
                .expect("order schedule");
        assert_eq!(on_order, Some(latest.id));
    }
    vn.assert_invariants().await;
}

/// FEE-3. With no schedule in force a `vn` place is `FEE_SCHEDULE_MISSING` and nothing is journaled.
#[tokio::test]
async fn fee3_missing_schedule_refuses_before_received() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("fee3-buyer", "071100000001").await;
    vn.credit(account.id, VND, 2_000_000).await;
    let token = vn.session("fee3-buyer").await;
    sqlx::query("DELETE FROM fee_schedules")
        .execute(&vn.db().postgres)
        .await
        .expect("drop schedules");

    let lines = ledger_lines_of(vn.db(), account.id).await;
    let reply = vn
        .place(&token, &vn.market.id, Side::Buy, 10_000, 100)
        .await;
    reply.rejected(400, "FEE_SCHEDULE_MISSING");
    vn.assert_refused_before_journal(&reply, account.id, lines)
        .await;
    assert!(get_fees(&vn, &vn.market.id).await["current"].is_null());
}

/// FEE-4. Preview of the `pay = 1000000` sell returns fee 1000 and tax 1000 with no ledger or journal row.
#[tokio::test]
async fn fee4_preview_matches_fill_amounts_without_writing() {
    let vn = setup_vn().await;
    vn.approve_vn_individual("fee4-seller", "071200000001")
        .await;
    let token = vn.session("fee4-seller").await;
    let ledger_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries")
        .fetch_one(&vn.db().postgres)
        .await
        .unwrap();
    let events_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM engine_events")
        .fetch_one(&vn.db().postgres)
        .await
        .unwrap();

    let preview = |side: &'static str| {
        vn.client
            .post(vn.server.url("/api/preview"))
            .bearer_auth(&token)
            .json(&json!({
                "market_id": vn.market.id,
                "side": side,
                "order_type": "limit",
                "price": "10000",
                "size": "100",
            }))
            .send()
    };
    let sell = preview("sell").await.expect("preview sell");
    assert_eq!(sell.status(), 200);
    let sell: Value = sell.json().await.expect("json");
    assert_eq!(sell["quote_amount"], "1000000");
    assert_eq!(sell["fee_amount"], "1000");
    assert_eq!(sell["fee_token"], VND);
    assert_eq!(sell["vat_amount"], "0");
    assert_eq!(sell["tax_amount"], "1000");
    assert_eq!(sell["net_quote"], "998000");
    assert_eq!(sell["tax_treatment"], "withholding");
    assert_eq!(sell["basis"], "limit");
    assert_eq!(sell["fee_schedule_id"], vn.opening_schedule.to_string());

    let buy: Value = preview("buy")
        .await
        .expect("preview buy")
        .json()
        .await
        .expect("json");
    assert_eq!(buy["fee_token"], BASE);
    assert_eq!(buy["tax_amount"], "0");
    assert!(buy["net_quote"].is_null());

    let ledger_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries")
        .fetch_one(&vn.db().postgres)
        .await
        .unwrap();
    let events_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM engine_events")
        .fetch_one(&vn.db().postgres)
        .await
        .unwrap();
    assert_eq!((ledger_after, events_after), (ledger_before, events_before));
}

// ============================================================================
// Related parties and devices
// ============================================================================

/// OWN-1. Two organizations sharing a beneficial owner never trade with each other; a third party fills
/// the bid; a trade inserted directly between the two organizations is rolled back by the trigger.
#[tokio::test]
async fn own1_shared_beneficial_owner_never_matches() {
    let vn = setup_vn().await;
    let shared_owner = "071300000099";
    let org_a = vn
        .approve_vn_organization("own1-org-a", "0109000001", shared_owner)
        .await;
    let org_b = vn
        .approve_vn_organization("own1-org-b", "0109000002", shared_owner)
        .await;
    assert_eq!(
        vn.db().account_match_keys(org_a.id).await.expect("keys a"),
        vn.db().account_match_keys(org_b.id).await.expect("keys b")
    );
    let third = vn.approve_vn_individual("own1-third", "071300000001").await;
    vn.credit(org_a.id, VND, 2_000_000).await;
    vn.credit(org_b.id, BASE, 100).await;
    vn.credit(third.id, BASE, 100).await;

    let bid = vn
        .place(
            &vn.session("own1-org-a").await,
            &vn.market.id,
            Side::Buy,
            10_000,
            100,
        )
        .await;
    bid.ok();
    let ask = vn
        .place(
            &vn.session("own1-org-b").await,
            &vn.market.id,
            Side::Sell,
            10_000,
            100,
        )
        .await;
    ask.ok();
    assert!(ask.trade_ids().is_empty(), "{}", ask.body);
    let trades: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trades")
        .fetch_one(&vn.db().postgres)
        .await
        .unwrap();
    assert_eq!(trades, 0);
    for order_id in [bid.order_id(), ask.order_id()] {
        let order = vn
            .db()
            .find_order(order_id)
            .await
            .expect("order")
            .expect("row");
        assert_eq!(order.status, backend::models::domain::OrderStatus::Pending);
    }

    let fill = vn
        .place(
            &vn.session("own1-third").await,
            &vn.market.id,
            Side::Sell,
            10_000,
            100,
        )
        .await;
    fill.ok();
    let trade_ids = fill.trade_ids();
    assert_eq!(trade_ids.len(), 1);
    let (buyer, seller): (Uuid, Uuid) =
        sqlx::query_as("SELECT buyer_account_id, seller_account_id FROM trades WHERE id = $1")
            .bind(trade_ids[0])
            .fetch_one(&vn.db().postgres)
            .await
            .expect("trade");
    assert_eq!((buyer, seller), (org_a.id, third.id));
    vn.assert_invariants().await;

    let mut tx = vn.db().begin_transaction().await.expect("tx");
    Db::insert_trade_tx(
        &mut tx,
        &Trade {
            id: Uuid::new_v4(),
            market_id: vn.market.id.clone(),
            buyer_account_id: org_a.id,
            seller_account_id: org_b.id,
            buyer_order_id: bid.order_id(),
            seller_order_id: ask.order_id(),
            price: 10_000,
            size: 1,
            quote_amount: 10_000,
            buyer_fee: 0,
            seller_fee: 0,
            maker_fee_bps_applied: 10,
            taker_fee_bps_applied: 10,
            side: Side::Sell,
            timestamp: Utc::now(),
            fee_schedule_id: Some(vn.opening_schedule),
            buyer_vat: 0,
            seller_vat: 0,
            tax_amount: 0,
            tax_parameter_id: None,
        },
    )
    .await
    .expect("deferred trigger fires at commit");
    let committed = tx.commit().await.map_err(ExchangeError::from_raised);
    assert!(
        matches!(committed, Err(ExchangeError::RelatedParty)),
        "{committed:?}"
    );
    let trades: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trades")
        .fetch_one(&vn.db().postgres)
        .await
        .unwrap();
    assert_eq!(trades, 1);
}

/// DEV-1. A `vn` place stores `device_id`, `client_ip` and server-assigned `source`, and the device row
/// records the User-Agent that was sent. A `source` in the body is `INVALID_PARAMETER` and writes nothing.
#[tokio::test]
async fn dev1_orders_carry_device_ip_and_source() {
    let vn = setup_vn().await;
    let account = vn.approve_vn_individual("dev1-buyer", "071400000001").await;
    vn.credit(account.id, VND, 2_000_000).await;
    let token = vn.session("dev1-buyer").await;
    let forged = Uuid::new_v4();
    vn.send_trade(
        &token,
        forged,
        json!({
            "type": "place_order",
            "command_id": forged,
            "market_id": vn.market.id,
            "side": "buy",
            "order_type": "limit",
            "price": "10000",
            "size": "100",
            "source": "house_bot",
        }),
    )
    .await
    .rejected(400, "INVALID_PARAMETER");
    assert_eq!(
        engine_events_for(vn.db(), forged).await,
        0,
        "a client source writes no journal row"
    );

    let command_id = Uuid::new_v4();
    let reply = vn
        .send_trade(
            &token,
            command_id,
            json!({
                "type": "place_order",
                "command_id": command_id,
                "market_id": vn.market.id,
                "side": "buy",
                "order_type": "limit",
                "price": "10000",
                "size": "100",
            }),
        )
        .await;
    reply.ok();

    let (device_id, client_ip, source): (Option<Uuid>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT device_id, client_ip, source FROM orders WHERE id = $1")
            .bind(reply.order_id())
            .fetch_one(&vn.db().postgres)
            .await
            .expect("order");
    let device_id = device_id.expect("device_id");
    assert_eq!(client_ip.as_deref(), Some(LOCALHOST));
    assert_eq!(source.as_deref(), Some("ui"));

    let (owner, user_agent, hash, first_ip): (Uuid, String, Vec<u8>, Option<String>) =
        sqlx::query_as(
            "SELECT account_id, user_agent, ua_hash, first_ip FROM devices WHERE id = $1",
        )
        .bind(device_id)
        .fetch_one(&vn.db().postgres)
        .await
        .expect("device");
    assert_eq!(owner, account.id);
    assert_eq!(user_agent, USER_AGENT);
    assert_eq!(hash, ua_hash(USER_AGENT.as_bytes()).to_vec());
    assert_eq!(first_ip.as_deref(), Some(LOCALHOST));
    assert_eq!(
        count(
            vn.db(),
            "SELECT COUNT(*) FROM devices WHERE account_id = $1",
            account.id
        )
        .await,
        1
    );

    let (event_device, event_ip, event_source): (Option<Uuid>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT device_id, ip, source FROM engine_events WHERE command_id = $1 AND state = 'received'")
            .bind(command_id)
            .fetch_one(&vn.db().postgres)
            .await
            .expect("received");
    assert_eq!(event_device, Some(device_id));
    assert_eq!(event_ip.as_deref(), Some(LOCALHOST));
    assert_eq!(event_source.as_deref(), Some("ui"));
    vn.assert_invariants().await;
}

/// REC-B. `ENGINE_FAULT=after_commit` on a taxed individual sale: a restarted process sees one tax
/// line and the right balances, and replaying the same `command_id` does not add a second tax line.
///
/// The resting buy is placed on the test server. The taxed sell goes only to a `fault_child` that
/// shares the database. The live engine then releases the fence so it cannot race the child.
#[cfg(feature = "test-tools")]
#[tokio::test]
async fn rec_b_kill_after_commit_keeps_one_tax_line() {
    use std::time::Duration;

    use backend::engine::MatchingEngine;
    use backend::models::domain::{
        CommandBody, EngineEvent, EngineRequest, OrderType, PlaceCommand,
    };
    use tokio::io::AsyncBufReadExt;
    use tokio::sync::{broadcast, mpsc};

    let vn = setup_vn().await;
    let seller = vn
        .approve_vn_individual("recb-seller", "079900000001")
        .await;
    let buyer = vn.approve_vn_individual("recb-buyer", "079900000002").await;
    vn.credit(seller.id, BASE, 100).await;
    vn.credit(buyer.id, VND, 2_000_000).await;
    let buyer_token = vn.session("recb-buyer").await;
    vn.place(&buyer_token, &vn.market.id, Side::Buy, 10_000, 100)
        .await
        .ok();

    let postgres_url = vn.server.test_db.postgres_url.clone();
    let clickhouse_url = vn.server.test_db.clickhouse_url.clone();
    let db = vn.db().clone();
    let market_id = vn.market.id.clone();
    let seller_id = seller.id;
    let store = vn.store.path().display().to_string();
    let seller_token = vn.session("recb-seller").await;
    vn.server.engine().resign().await;

    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_fault_child"))
        .env("PG_URL", &postgres_url)
        .env("CH_URL", &clickhouse_url)
        .env("ENGINE_FAULT", "after_commit")
        .env("VENUE_ID", venue::VN)
        .env("PII_KEY", "11".repeat(32))
        .env("PII_HMAC_KEY", "22".repeat(32))
        .env("KYC_STORE", &store)
        .env("PORT", "0")
        .env("RUST_LOG", "error")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn fault child");
    let stdout = child.stdout.take().expect("stdout");
    let mut lines = tokio::io::BufReader::new(stdout).lines();
    let ready = tokio::time::timeout(Duration::from_secs(30), lines.next_line())
        .await
        .expect("child ready timeout")
        .expect("stdout")
        .unwrap_or_default();
    assert!(ready.starts_with("READY "), "child said {ready}");
    let base = format!("http://{}", ready.trim_start_matches("READY ").trim());

    let command_id = Uuid::new_v4();
    let _ = vn
        .client
        .post(format!("{base}/api/trade"))
        .bearer_auth(&seller_token)
        .header("user-agent", USER_AGENT)
        .json(&json!({
            "type": "place_order",
            "command_id": command_id,
            "market_id": market_id,
            "side": "sell",
            "order_type": "limit",
            "price": "10000",
            "size": "100",
        }))
        .send()
        .await;
    let status = tokio::time::timeout(Duration::from_secs(15), child.wait())
        .await
        .expect("child stayed up")
        .expect("wait");
    assert!(!status.success());

    let trades: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, tax_amount::TEXT FROM trades WHERE seller_account_id = $1 ORDER BY timestamp",
    )
    .bind(seller_id)
    .fetch_all(&db.postgres)
    .await
    .expect("trades");
    assert_eq!(trades.len(), 1);
    let (trade_id, tax_text) = &trades[0];
    assert_eq!(tax_text.parse::<u128>().unwrap(), 1_000);
    assert_eq!(withholding_of(&db, *trade_id).await, (1, 1_000));
    assert_eq!(tax_lines_of(&db, *trade_id).await, (1, 1_000));
    let (available, locked) = vn.balance(seller_id, VND).await;
    assert_eq!(available, 998_000);
    assert_eq!(locked, 0);
    assert!(invariant_rows(&db).await.expect("invariants").is_empty());

    // Fresh engine rebuilt from PostgreSQL; do not reuse the idle test-server engine.
    let (tx, rx) = mpsc::channel(16);
    let (events, _) = broadcast::channel::<EngineEvent>(16);
    let engine = MatchingEngine::new(db.clone(), rx, events);
    tokio::spawn(async move {
        engine.run().await;
    });
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    tx.send(EngineRequest::Place(PlaceCommand {
        command_id,
        account_id: seller_id,
        order_id: Uuid::new_v4(),
        market_id: market_id.clone(),
        side: Side::Sell,
        order_type: OrderType::Limit,
        price: 10_000,
        size: 100,
        request: CommandBody::Place {
            market_id,
            side: Side::Sell,
            order_type: OrderType::Limit,
            price: "10000".to_string(),
            size: "100".to_string(),
        },
        ip: Some(LOCALHOST.to_string()),
        device_id: None,
        source: Some(OrderSource::Ui),
        response_tx: Some(response_tx),
    }))
    .await
    .expect("replay send");
    response_rx
        .await
        .expect("replay reply")
        .expect("stored success");
    assert_eq!(withholding_of(&db, *trade_id).await, (1, 1_000));
    assert_eq!(tax_lines_of(&db, *trade_id).await, (1, 1_000));
    assert_eq!(vn.balance(seller_id, VND).await.0, 998_000);
}

#[tokio::test]
async fn account_lists_devices_and_export_destinations() {
    let vn = setup_vn().await;
    let address = "0x00000000000000000000000000000000000000b1";
    vn.draft(address).await;
    let token = vn.session(address).await;

    let unauth = vn
        .client
        .get(vn.server.url("/api/devices"))
        .send()
        .await
        .expect("devices unauth");
    assert_eq!(unauth.status(), 401);

    let devices = vn
        .client
        .get(vn.server.url("/api/devices"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("devices");
    assert_eq!(devices.status(), 200);
    let body: Value = devices.json().await.expect("devices json");
    let rows = body["devices"].as_array().expect("devices array");
    assert!(
        rows.iter()
            .any(|row| row["user_agent"] == USER_AGENT && row["current"] == true),
        "{body}"
    );

    let destinations = vn
        .client
        .get(vn.server.url("/api/kyc/export-destinations"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("destinations");
    assert_eq!(destinations.status(), 200);
    let body: Value = destinations.json().await.expect("destinations json");
    let ids = body["destinations"].as_array().expect("destinations array");
    assert!(!ids.iter().any(|id| id == "vn"), "{body}");
    assert!(!ids.iter().any(|id| id == "intl"), "{body}");
    assert!(ids.is_empty(), "{body}");
}
