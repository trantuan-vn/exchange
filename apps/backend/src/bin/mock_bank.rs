//! Local stand-in for the Vietnam lab rails: partner bank for VND, plus the
//! outside-the-venue wallets used to try BTC and ETH deposits and withdrawals.
//!
//! Speaks the three rails `fiatd` understands: bank API, statement files, and a
//! Napas-shaped inquiry/payment pair. Chain actions call the local regtest and
//! Anvil nodes.
//!
//! Not for production. `MOCK_BANK_ADDR` (default `0.0.0.0:9093`), `MOCK_BANK_TOKEN`
//! (default `local-mock-bank`), `MOCK_BANK_DATA`, `FIAT_FILE_INBOX`, `FIAT_FILE_OUTBOX`,
//! `BITCOIN_RPC_URL`, `BITCOIN_RPC_USER`, `BITCOIN_RPC_PASSWORD`, `BITCOIN_WALLET`,
//! `EVM_RPC_URL`, `EVM_FAUCET`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;

const UI: &str = include_str!("mock_bank_ui.html");
const ETH_PAYEE: &str = "0x70997970c51812dc3a010c7d01b50e0d17dc79c8";

#[derive(Clone)]
struct App {
    token: String,
    inner: Arc<Mutex<Ledger>>,
    data_path: PathBuf,
    inbox: Option<PathBuf>,
    outbox: Option<PathBuf>,
    http: reqwest::Client,
    bitcoin_rpc: String,
    bitcoin_user: String,
    bitcoin_password: String,
    bitcoin_wallet: String,
    evm_rpc: String,
    evm_from: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Account {
    name: String,
    balance: i128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Line {
    seq: u64,
    purpose: String,
    bank_ref: String,
    amount: i128,
    narrative: String,
    counterparty_account: Option<String>,
    counterparty_name: Option<String>,
    reported_balance: i128,
    outcome: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Ledger {
    next_seq: u64,
    venue: HashMap<String, i128>,
    customers: HashMap<String, Account>,
    lines: Vec<Line>,
}

impl Default for Ledger {
    fn default() -> Self {
        let mut venue = HashMap::new();
        venue.insert("client".into(), 0);
        venue.insert("fee_tax".into(), 0);
        venue.insert("house".into(), 0);
        let mut customers = HashMap::new();
        customers.insert(
            "0123456789".into(),
            Account {
                name: "NGUYEN VAN A".into(),
                balance: 50_000_000,
            },
        );
        Self {
            next_seq: 1,
            venue,
            customers,
            lines: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
struct AfterQuery {
    after: Option<String>,
    account: Option<String>,
}

#[derive(Deserialize)]
struct NapasStatement {
    account_purpose: String,
    after: Option<String>,
}

#[derive(Deserialize)]
struct Payout {
    reference: String,
    amount: String,
    destination_account: String,
    purpose: Option<String>,
}

#[derive(Deserialize)]
struct OpenAccount {
    account_number: String,
    name: String,
    balance: Option<String>,
}

#[derive(Deserialize)]
struct Deposit {
    from_account: String,
    amount: String,
    narrative: String,
    purpose: Option<String>,
}

#[derive(Deserialize)]
struct ChainSend {
    to: String,
    amount: String,
}

#[derive(Deserialize)]
struct ChainGenerate {
    blocks: u32,
}

#[derive(Deserialize)]
struct ChainAddress {
    address: String,
}

#[tokio::main]
async fn main() {
    let addr: SocketAddr = std::env::var("MOCK_BANK_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:9093".into())
        .parse()
        .expect("MOCK_BANK_ADDR");
    let token = std::env::var("MOCK_BANK_TOKEN").unwrap_or_else(|_| "local-mock-bank".into());
    let data_path = PathBuf::from(
        std::env::var("MOCK_BANK_DATA").unwrap_or_else(|_| "/data/mock-bank/state.json".into()),
    );
    let inbox = std::env::var("FIAT_FILE_INBOX").ok().map(PathBuf::from);
    let outbox = std::env::var("FIAT_FILE_OUTBOX").ok().map(PathBuf::from);
    if let Some(parent) = data_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let ledger = load_ledger(&data_path).unwrap_or_default();
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("http client");
    let app = App {
        token,
        inner: Arc::new(Mutex::new(ledger)),
        data_path,
        inbox: inbox.clone(),
        outbox: outbox.clone(),
        http,
        bitcoin_rpc: std::env::var("BITCOIN_RPC_URL")
            .unwrap_or_else(|_| "http://chain-bitcoin:18443".into()),
        bitcoin_user: std::env::var("BITCOIN_RPC_USER").unwrap_or_else(|_| "local".into()),
        bitcoin_password: std::env::var("BITCOIN_RPC_PASSWORD").unwrap_or_else(|_| "local".into()),
        bitcoin_wallet: std::env::var("BITCOIN_WALLET").unwrap_or_else(|_| "thu".into()),
        evm_rpc: std::env::var("EVM_RPC_URL").unwrap_or_else(|_| "http://chain-evm:8545".into()),
        evm_from: std::env::var("EVM_FAUCET")
            .unwrap_or_else(|_| "0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266".into()),
    };
    if let Some(dir) = inbox {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Some(dir) = outbox.clone() {
        let _ = std::fs::create_dir_all(&dir);
        let poll = app.clone();
        tokio::spawn(async move {
            loop {
                if let Err(error) = poll_outbox(&poll).await {
                    eprintln!("mock bank outbox: {error}");
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
    let router = Router::new()
        .route("/", get(ui))
        .route("/health", get(|| async { "ok" }))
        .route("/v1/accounts/{purpose}/statements", get(bank_statements))
        .route("/v1/payouts", post(bank_payout))
        .route("/napas/v2/statement", post(napas_statement))
        .route("/napas/v2/payment", post(napas_payout))
        .route("/ui/accounts", post(ui_open))
        .route("/ui/deposit", post(ui_deposit))
        .route("/ui/state", get(ui_state))
        .route("/ui/assets", get(ui_assets))
        .route("/ui/btc/status", get(ui_btc_status))
        .route("/ui/btc/setup", post(ui_btc_setup))
        .route("/ui/btc/send", post(ui_btc_send))
        .route("/ui/btc/generate", post(ui_btc_generate))
        .route("/ui/btc/balance", post(ui_btc_balance))
        .route("/ui/btc/address", post(ui_btc_address))
        .route("/ui/eth/status", get(ui_eth_status))
        .route("/ui/eth/send", post(ui_eth_send))
        .route("/ui/eth/balance", post(ui_eth_balance))
        .with_state(app);
    println!("mock bank listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind");
    axum::serve(listener, router).await.expect("serve");
}

async fn ui() -> Html<&'static str> {
    Html(UI)
}

async fn ui_state(State(app): State<App>) -> Json<serde_json::Value> {
    let ledger = app.inner.lock().await;
    Json(serde_json::json!({
        "venue": ledger.venue,
        "customers": ledger.customers,
        "lines": ledger.lines,
    }))
}

async fn ui_assets() -> Json<Value> {
    Json(json!([
        {
            "id": "VND",
            "name": "Đồng Việt Nam",
            "family": "fiat",
            "group": "Tiền pháp định",
            "network": "ngân hàng đối tác",
            "ready": true
        },
        {
            "id": "BTC",
            "name": "Bitcoin",
            "family": "bitcoin",
            "group": "Bitcoin",
            "network": "bitcoin-regtest",
            "ready": true
        },
        {
            "id": "ETH",
            "name": "Ethereum",
            "family": "evm",
            "group": "EVM",
            "network": "eip155:31337",
            "ready": true
        }
    ]))
}

async fn ui_open(State(app): State<App>, Json(body): Json<OpenAccount>) -> impl IntoResponse {
    let number = digits(&body.account_number);
    if !(6..=20).contains(&number.len()) || body.name.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "account").into_response();
    }
    let balance = body
        .balance
        .as_deref()
        .unwrap_or("10000000")
        .parse::<i128>()
        .unwrap_or(10_000_000);
    let mut ledger = app.inner.lock().await;
    ledger.customers.insert(
        number,
        Account {
            name: body.name.trim().to_string(),
            balance,
        },
    );
    persist(&app, &ledger);
    StatusCode::NO_CONTENT.into_response()
}

async fn ui_deposit(State(app): State<App>, Json(body): Json<Deposit>) -> impl IntoResponse {
    match apply_deposit(&app, body).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
    }
}

async fn ui_btc_status(State(app): State<App>) -> impl IntoResponse {
    Json(btc_status(&app).await)
}

async fn ui_btc_setup(State(app): State<App>) -> impl IntoResponse {
    match btc_setup(&app).await {
        Ok(status) => Json(status).into_response(),
        Err(message) => chain_error(message),
    }
}

async fn ui_btc_send(State(app): State<App>, Json(body): Json<ChainSend>) -> impl IntoResponse {
    match btc_send(&app, &body.to, &body.amount).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => chain_error(message),
    }
}

async fn ui_btc_generate(
    State(app): State<App>,
    Json(body): Json<ChainGenerate>,
) -> impl IntoResponse {
    match btc_generate(&app, body.blocks).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => chain_error(message),
    }
}

async fn ui_btc_balance(
    State(app): State<App>,
    Json(body): Json<ChainAddress>,
) -> impl IntoResponse {
    match btc_address_balance(&app, &body.address).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => chain_error(message),
    }
}

async fn ui_btc_address(State(app): State<App>) -> impl IntoResponse {
    match btc_new_address(&app).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => chain_error(message),
    }
}

async fn ui_eth_status(State(app): State<App>) -> impl IntoResponse {
    Json(eth_status(&app).await)
}

async fn ui_eth_send(State(app): State<App>, Json(body): Json<ChainSend>) -> impl IntoResponse {
    match eth_send(&app, &body.to, &body.amount).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => chain_error(message),
    }
}

async fn ui_eth_balance(
    State(app): State<App>,
    Json(body): Json<ChainAddress>,
) -> impl IntoResponse {
    match eth_address_balance(&app, &body.address).await {
        Ok(result) => Json(result).into_response(),
        Err(message) => chain_error(message),
    }
}

fn chain_error(message: String) -> axum::response::Response {
    let status = if message.contains("chưa chạy") || message.contains("không gọi được") {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::BAD_REQUEST
    };
    (status, Json(json!({ "error": message }))).into_response()
}

async fn bank_statements(
    State(app): State<App>,
    headers: HeaderMap,
    axum::extract::Path(purpose): axum::extract::Path<String>,
    Query(query): Query<AfterQuery>,
) -> impl IntoResponse {
    if !authorized(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let _ = query.account;
    Json(page(&app, &purpose, query.after.as_deref().unwrap_or("")).await).into_response()
}

async fn napas_statement(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<NapasStatement>,
) -> impl IntoResponse {
    if !authorized(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(
        page(
            &app,
            &body.account_purpose,
            body.after.as_deref().unwrap_or(""),
        )
        .await,
    )
    .into_response()
}

async fn bank_payout(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<Payout>,
) -> impl IntoResponse {
    payout(&app, &headers, body).await
}

async fn napas_payout(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<Payout>,
) -> impl IntoResponse {
    payout(&app, &headers, body).await
}

async fn payout(app: &App, headers: &HeaderMap, body: Payout) -> axum::response::Response {
    if !authorized(app, headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match apply_payout(app, body).await {
        Ok(rail_ref) => {
            Json(serde_json::json!({ "rail_ref": rail_ref, "status": "accepted" })).into_response()
        }
        Err(message) => (StatusCode::BAD_REQUEST, message).into_response(),
    }
}

async fn page(app: &App, purpose: &str, after: &str) -> serde_json::Value {
    let ledger = app.inner.lock().await;
    let after_seq = after.parse::<u64>().unwrap_or(0);
    let lines: Vec<_> = ledger
        .lines
        .iter()
        .filter(|line| line.purpose == purpose && line.seq > after_seq)
        .map(line_json)
        .collect();
    let next = ledger
        .lines
        .iter()
        .filter(|line| line.purpose == purpose)
        .map(|line| line.seq)
        .max()
        .unwrap_or(after_seq);
    serde_json::json!({ "lines": lines, "next_cursor": next.to_string() })
}

async fn apply_deposit(app: &App, body: Deposit) -> Result<(), String> {
    let amount = body
        .amount
        .parse::<i128>()
        .map_err(|_| "amount".to_string())?;
    if amount <= 0 {
        return Err("amount".into());
    }
    let from = digits(&body.from_account);
    let purpose = body.purpose.unwrap_or_else(|| "client".into());
    let mut ledger = app.inner.lock().await;
    let customer = ledger
        .customers
        .get_mut(&from)
        .ok_or_else(|| "unknown customer account".to_string())?;
    if customer.balance < amount {
        return Err("insufficient customer balance".into());
    }
    customer.balance -= amount;
    let name = customer.name.clone();
    let venue = ledger.venue.entry(purpose.clone()).or_insert(0);
    *venue += amount;
    let reported = *venue;
    let seq = ledger.next_seq;
    ledger.next_seq += 1;
    let line = Line {
        seq,
        purpose: purpose.clone(),
        bank_ref: format!("IN{seq}"),
        amount,
        narrative: body.narrative,
        counterparty_account: Some(from),
        counterparty_name: Some(name),
        reported_balance: reported,
        outcome: None,
    };
    ledger.lines.push(line.clone());
    persist(app, &ledger);
    drop(ledger);
    write_inbox(app, &purpose, &line).await;
    Ok(())
}

async fn apply_payout(app: &App, body: Payout) -> Result<String, String> {
    let amount = body
        .amount
        .parse::<i128>()
        .map_err(|_| "amount".to_string())?;
    if amount <= 0 {
        return Err("amount".into());
    }
    let dest = digits(&body.destination_account);
    let mut ledger = app.inner.lock().await;
    if ledger
        .lines
        .iter()
        .any(|line| line.narrative.contains(&body.reference) && line.amount < 0)
    {
        return Ok(format!("DUP{}", body.reference));
    }
    let current = *ledger.venue.entry("client".into()).or_insert(0);
    if current < amount {
        let seq = ledger.next_seq;
        ledger.next_seq += 1;
        let line = Line {
            seq,
            purpose: "client".into(),
            bank_ref: format!("OUT{seq}"),
            amount: -amount,
            narrative: format!("chi tra {}", body.reference),
            counterparty_account: Some(dest),
            counterparty_name: None,
            reported_balance: current,
            outcome: Some("rejected".into()),
        };
        ledger.lines.push(line.clone());
        persist(app, &ledger);
        drop(ledger);
        write_inbox(app, "client", &line).await;
        return Ok(format!("REJ{seq}"));
    }
    let reported = current - amount;
    ledger.venue.insert("client".into(), reported);
    ledger
        .customers
        .entry(dest.clone())
        .or_insert(Account {
            name: "PAYEE".into(),
            balance: 0,
        })
        .balance += amount;
    let seq = ledger.next_seq;
    ledger.next_seq += 1;
    let narrative = match body.purpose {
        Some(purpose) if !purpose.is_empty() => format!("chi tra {} {}", body.reference, purpose),
        _ => format!("chi tra {}", body.reference),
    };
    let line = Line {
        seq,
        purpose: "client".into(),
        bank_ref: format!("OUT{seq}"),
        amount: -amount,
        narrative,
        counterparty_account: Some(dest),
        counterparty_name: None,
        reported_balance: reported,
        outcome: Some("settled".into()),
    };
    ledger.lines.push(line.clone());
    persist(app, &ledger);
    drop(ledger);
    write_inbox(app, "client", &line).await;
    Ok(format!("PAY{seq}"))
}

async fn poll_outbox(app: &App) -> Result<(), String> {
    let Some(outbox) = &app.outbox else {
        return Ok(());
    };
    let mut dir = tokio::fs::read_dir(outbox)
        .await
        .map_err(|e| e.to_string())?;
    while let Some(entry) = dir.next_entry().await.map_err(|e| e.to_string())? {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let body = tokio::fs::read_to_string(&path)
            .await
            .map_err(|e| e.to_string())?;
        let payout: Payout = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        apply_payout(app, payout).await?;
        let done = outbox.join("done");
        let _ = tokio::fs::create_dir_all(&done).await;
        let dest = done.join(path.file_name().unwrap_or_default());
        let _ = tokio::fs::rename(&path, dest).await;
    }
    Ok(())
}

async fn write_inbox(app: &App, purpose: &str, line: &Line) {
    let Some(inbox) = &app.inbox else {
        return;
    };
    let _ = tokio::fs::create_dir_all(inbox).await;
    let name = format!("{}-{}.json", purpose, line.bank_ref);
    let batch = serde_json::json!({
        "purpose": purpose,
        "lines": [line_json(line)],
    });
    let _ = tokio::fs::write(
        inbox.join(name),
        serde_json::to_vec_pretty(&batch).unwrap_or_default(),
    )
    .await;
}

fn line_json(line: &Line) -> serde_json::Value {
    serde_json::json!({
        "bank_ref": line.bank_ref,
        "amount": line.amount.to_string(),
        "narrative": line.narrative,
        "counterparty_account": line.counterparty_account,
        "counterparty_name": line.counterparty_name,
        "reported_balance": line.reported_balance.to_string(),
        "outcome": line.outcome,
    })
}

fn persist(app: &App, ledger: &Ledger) {
    if let Ok(bytes) = serde_json::to_vec_pretty(ledger) {
        let _ = std::fs::write(&app.data_path, bytes);
    }
}

fn load_ledger(path: &PathBuf) -> Option<Ledger> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn authorized(app: &App, headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == format!("Bearer {}", app.token))
}

fn digits(raw: &str) -> String {
    raw.chars().filter(|c| c.is_ascii_digit()).collect()
}

async fn rpc(
    app: &App,
    url: &str,
    user: Option<(&str, &str)>,
    method: &str,
    params: Value,
) -> Result<Value, String> {
    let mut request = app.http.post(url).json(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    }));
    if let Some((name, password)) = user {
        request = request.basic_auth(name, Some(password));
    }
    let response = request.send().await.map_err(|_| {
        format!("Node {method} không gọi được. Chạy just compose-vn-chains rồi thử lại.")
    })?;
    let status = response.status();
    let mut body: Value = response
        .json()
        .await
        .map_err(|_| format!("Node trả lời không đọc được (HTTP {}).", status.as_u16()))?;
    if let Some(error) = body.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("rpc error");
        return Err(format!("{method}: {message}"));
    }
    if !status.is_success() {
        return Err(format!("{method}: HTTP {}", status.as_u16()));
    }
    body.get_mut("result")
        .map(Value::take)
        .ok_or_else(|| format!("{method}: thiếu result"))
}

fn bitcoin_wallet_url(app: &App) -> String {
    format!(
        "{}/wallet/{}",
        app.bitcoin_rpc.trim_end_matches('/'),
        app.bitcoin_wallet
    )
}

async fn btc(app: &App, wallet: bool, method: &str, params: Value) -> Result<Value, String> {
    let url = if wallet {
        bitcoin_wallet_url(app)
    } else {
        app.bitcoin_rpc.clone()
    };
    rpc(
        app,
        &url,
        Some((&app.bitcoin_user, &app.bitcoin_password)),
        method,
        params,
    )
    .await
}

async fn evm(app: &App, method: &str, params: Value) -> Result<Value, String> {
    rpc(app, &app.evm_rpc, None, method, params).await
}

fn json_f64(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|n| n as f64))
        .or_else(|| value.as_u64().map(|n| n as f64))
        .or_else(|| value.as_str()?.parse().ok())
}

fn format_btc(amount: f64) -> String {
    format!("{amount:.8}")
}

fn parse_btc(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().replace(',', ".");
    let amount: f64 = normalized
        .parse()
        .map_err(|_| "Số BTC không hợp lệ.".to_string())?;
    if !(amount.is_finite() && amount > 0.0 && amount <= 21_000_000.0) {
        return Err("Số BTC phải lớn hơn 0.".into());
    }
    Ok(format_btc(amount))
}

fn parse_units(raw: &str, decimals: u32) -> Result<u128, String> {
    let normalized = raw.trim().replace(',', ".");
    if normalized.is_empty() {
        return Err("Thiếu số lượng.".into());
    }
    let (whole, frac) = match normalized.split_once('.') {
        Some((whole, frac)) => (whole, frac),
        None => (normalized.as_str(), ""),
    };
    if whole.starts_with('-') || frac.len() > decimals as usize {
        return Err("Số lượng không hợp lệ.".into());
    }
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return Err("Số lượng không hợp lệ.".into());
    }
    let whole = if whole.is_empty() { "0" } else { whole };
    let mut digits = String::from(whole);
    digits.push_str(frac);
    digits.extend(std::iter::repeat('0').take(decimals as usize - frac.len()));
    let value = digits
        .parse::<u128>()
        .map_err(|_| "Số lượng quá lớn.".to_string())?;
    if value == 0 {
        return Err("Số lượng phải lớn hơn 0.".into());
    }
    Ok(value)
}

fn format_units(value: u128, decimals: u32) -> String {
    let base = 10u128.pow(decimals);
    let whole = value / base;
    let frac = value % base;
    if frac == 0 {
        return whole.to_string();
    }
    let mut frac_text = format!("{frac:0width$}", width = decimals as usize);
    while frac_text.ends_with('0') {
        frac_text.pop();
    }
    format!("{whole}.{frac_text}")
}

fn hex_u128(value: u128) -> String {
    format!("0x{value:x}")
}

fn parse_hex_u128(raw: &str) -> Result<u128, String> {
    let digits = raw
        .strip_prefix("0x")
        .ok_or_else(|| "Số hex không hợp lệ.".to_string())?
        .trim_start_matches('0');
    if digits.is_empty() {
        return Ok(0);
    }
    u128::from_str_radix(digits, 16).map_err(|_| "Số hex không hợp lệ.".into())
}

fn clean_btc_address(raw: &str) -> Result<String, String> {
    let address = raw.trim().to_string();
    if address.len() < 14 || address.contains(char::is_whitespace) {
        return Err("Địa chỉ Bitcoin không hợp lệ.".into());
    }
    Ok(address)
}

fn clean_eth_address(raw: &str) -> Result<String, String> {
    let address = raw.trim().to_ascii_lowercase();
    let hex = address
        .strip_prefix("0x")
        .ok_or_else(|| "Địa chỉ ETH phải bắt đầu bằng 0x.".to_string())?;
    if hex.len() != 40 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Địa chỉ ETH phải gồm 0x và 40 ký tự hex.".into());
    }
    Ok(address)
}

async fn btc_status(app: &App) -> Value {
    match btc_status_inner(app).await {
        Ok(status) => status,
        Err(error) => json!({
            "online": false,
            "wallet": app.bitcoin_wallet,
            "error": error
        }),
    }
}

async fn btc_status_inner(app: &App) -> Result<Value, String> {
    let height = btc(app, false, "getblockcount", json!([]))
        .await?
        .as_u64()
        .ok_or_else(|| "getblockcount".to_string())?;
    let wallets = btc(app, false, "listwallets", json!([]))
        .await
        .unwrap_or(json!([]));
    let loaded = wallets
        .as_array()
        .map(|items| {
            items
                .iter()
                .any(|item| item.as_str() == Some(app.bitcoin_wallet.as_str()))
        })
        .unwrap_or(false);
    let (trusted, immature) = if loaded {
        let balances = btc(app, true, "getbalances", json!([])).await.ok();
        let trusted = balances
            .as_ref()
            .and_then(|value| value.pointer("/mine/trusted"))
            .and_then(json_f64)
            .unwrap_or(0.0);
        let immature = balances
            .as_ref()
            .and_then(|value| value.pointer("/mine/immature"))
            .and_then(json_f64)
            .unwrap_or(0.0);
        (trusted, immature)
    } else {
        (0.0, 0.0)
    };
    Ok(json!({
        "online": true,
        "height": height,
        "wallet": app.bitcoin_wallet,
        "wallet_loaded": loaded,
        "trusted": format_btc(trusted),
        "immature": format_btc(immature),
        "ready": loaded && trusted > 0.0
    }))
}

async fn ensure_btc_wallet(app: &App) -> Result<(), String> {
    let wallets = btc(app, false, "listwallets", json!([])).await?;
    let loaded = wallets
        .as_array()
        .map(|items| {
            items
                .iter()
                .any(|item| item.as_str() == Some(app.bitcoin_wallet.as_str()))
        })
        .unwrap_or(false);
    if loaded {
        return Ok(());
    }
    if btc(app, false, "loadwallet", json!([app.bitcoin_wallet]))
        .await
        .is_ok()
    {
        return Ok(());
    }
    btc(app, false, "createwallet", json!([app.bitcoin_wallet])).await?;
    Ok(())
}

async fn btc_setup(app: &App) -> Result<Value, String> {
    ensure_btc_wallet(app).await?;
    let status = btc_status_inner(app).await?;
    let trusted = status
        .get("trusted")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0);
    let immature = status
        .get("immature")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0);
    if trusted == 0.0 && immature == 0.0 {
        btc_generate(app, 101).await?;
    } else if trusted == 0.0 && immature > 0.0 {
        let height = status.get("height").and_then(Value::as_u64).unwrap_or(0);
        if height < 101 {
            btc_generate(app, (101 - height) as u32).await?;
        }
    }
    btc_status_inner(app).await
}

async fn btc_mine_address(app: &App) -> Result<String, String> {
    ensure_btc_wallet(app).await?;
    btc(app, true, "getnewaddress", json!(["mine", "bech32"]))
        .await?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "Không lấy được địa chỉ đào.".into())
}

async fn btc_generate(app: &App, blocks: u32) -> Result<Value, String> {
    if blocks == 0 || blocks > 200 {
        return Err("Số khối phải từ 1 đến 200.".into());
    }
    let address = btc_mine_address(app).await?;
    let hashes = btc(app, false, "generatetoaddress", json!([blocks, address])).await?;
    let height = btc(app, false, "getblockcount", json!([]))
        .await?
        .as_u64()
        .unwrap_or(0);
    Ok(json!({
        "blocks": blocks,
        "height": height,
        "hashes": hashes
    }))
}

async fn btc_send(app: &App, to: &str, amount: &str) -> Result<Value, String> {
    let address = clean_btc_address(to)?;
    let amount = parse_btc(amount)?;
    ensure_btc_wallet(app).await?;
    let txid = btc(app, true, "sendtoaddress", json!([address, amount]))
        .await?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "sendtoaddress không trả mã giao dịch.".to_string())?;
    Ok(json!({
        "txid": txid,
        "to": address,
        "amount": amount
    }))
}

async fn btc_new_address(app: &App) -> Result<Value, String> {
    ensure_btc_wallet(app).await?;
    let address = btc(app, true, "getnewaddress", json!(["rut", "bech32"]))
        .await?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "Không tạo được địa chỉ nhận.".to_string())?;
    Ok(json!({ "address": address }))
}

async fn btc_address_balance(app: &App, address: &str) -> Result<Value, String> {
    let address = clean_btc_address(address)?;
    let scan = btc(
        app,
        false,
        "scantxoutset",
        json!(["start", [format!("addr({address})")]]),
    )
    .await?;
    let total = scan.get("total_amount").and_then(json_f64).unwrap_or(0.0);
    Ok(json!({
        "address": address,
        "balance": format_btc(total)
    }))
}

async fn eth_status(app: &App) -> Value {
    match eth_status_inner(app).await {
        Ok(status) => status,
        Err(error) => json!({
            "online": false,
            "from": app.evm_from,
            "payee": ETH_PAYEE,
            "error": error
        }),
    }
}

async fn eth_status_inner(app: &App) -> Result<Value, String> {
    let chain_id = parse_hex_u128(
        evm(app, "eth_chainId", json!([]))
            .await?
            .as_str()
            .ok_or_else(|| "eth_chainId".to_string())?,
    )?;
    let height = parse_hex_u128(
        evm(app, "eth_blockNumber", json!([]))
            .await?
            .as_str()
            .ok_or_else(|| "eth_blockNumber".to_string())?,
    )?;
    let from = clean_eth_address(&app.evm_from)?;
    let balance = parse_hex_u128(
        evm(app, "eth_getBalance", json!([from, "latest"]))
            .await?
            .as_str()
            .ok_or_else(|| "eth_getBalance".to_string())?,
    )?;
    Ok(json!({
        "online": true,
        "chain_id": chain_id,
        "height": height,
        "from": from,
        "payee": ETH_PAYEE,
        "balance": format_units(balance, 18),
        "ready": chain_id == 31337
    }))
}

async fn eth_send(app: &App, to: &str, amount: &str) -> Result<Value, String> {
    let to = clean_eth_address(to)?;
    let from = clean_eth_address(&app.evm_from)?;
    let wei = parse_units(amount, 18)?;
    let txid = evm(
        app,
        "eth_sendTransaction",
        json!([{
            "from": from,
            "to": to,
            "value": hex_u128(wei)
        }]),
    )
    .await?
    .as_str()
    .map(str::to_string)
    .ok_or_else(|| "eth_sendTransaction không trả mã giao dịch.".to_string())?;
    let mut receipt = Value::Null;
    for _ in 0..40 {
        if let Ok(value) = evm(app, "eth_getTransactionReceipt", json!([txid.clone()])).await {
            if !value.is_null() {
                receipt = value;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let status = receipt
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("pending");
    if status == "0x0" {
        return Err(format!("Giao dịch {txid} bị revert."));
    }
    Ok(json!({
        "txid": txid,
        "to": to,
        "amount": format_units(wei, 18),
        "status": if status == "0x1" { "success" } else { "pending" }
    }))
}

async fn eth_address_balance(app: &App, address: &str) -> Result<Value, String> {
    let address = clean_eth_address(address)?;
    let balance = parse_hex_u128(
        evm(app, "eth_getBalance", json!([address, "latest"]))
            .await?
            .as_str()
            .ok_or_else(|| "eth_getBalance".to_string())?,
    )?;
    Ok(json!({
        "address": address,
        "balance": format_units(balance, 18)
    }))
}
