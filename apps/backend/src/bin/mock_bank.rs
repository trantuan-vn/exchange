//! Local stand-in for a Vietnamese partner bank. Speaks the three rails `fiatd` understands:
//! bank API, statement files, and a Napas-shaped inquiry/payment pair.
//!
//! Not for production. `MOCK_BANK_ADDR` (default `0.0.0.0:9093`), `MOCK_BANK_TOKEN`
//! (default `local-mock-bank`), `MOCK_BANK_DATA`, `FIAT_FILE_INBOX`, `FIAT_FILE_OUTBOX`.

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
use tokio::sync::Mutex;

#[derive(Clone)]
struct App {
    token: String,
    inner: Arc<Mutex<Ledger>>,
    data_path: PathBuf,
    inbox: Option<PathBuf>,
    outbox: Option<PathBuf>,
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
    let app = App {
        token,
        inner: Arc::new(Mutex::new(ledger)),
        data_path,
        inbox: inbox.clone(),
        outbox: outbox.clone(),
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

const UI: &str = r#"<!doctype html>
<html lang="vi">
<head>
  <meta charset="utf-8"/>
  <title>Ngân hàng giả</title>
  <style>
    body { font-family: sans-serif; max-width: 720px; margin: 2rem auto; color: #111; background: #fff; }
    label { display: block; margin: .6rem 0 .2rem; }
    input { width: 100%; padding: .4rem; }
    button { margin-top: .8rem; padding: .4rem .8rem; }
    pre { background: #f4f4f4; padding: 1rem; overflow: auto; }
  </style>
</head>
<body>
  <h1>Ngân hàng giả</h1>
  <p>Dùng để thử nạp và rút VND. Token API mặc định: <code>local-mock-bank</code>.</p>
  <h2>Mở tài khoản khách</h2>
  <label>Số tài khoản <input id="openNumber" value="0123456789"/></label>
  <label>Tên chủ <input id="openName" value="NGUYEN VAN A"/></label>
  <label>Số dư <input id="openBalance" value="50000000"/></label>
  <button onclick="openAccount()">Lưu tài khoản</button>
  <h2>Chuyển vào sàn</h2>
  <label>Từ tài khoản <input id="from" value="0123456789"/></label>
  <label>Số tiền <input id="amount" value="1000000"/></label>
  <label>Nội dung (dán mã EX…) <input id="memo" placeholder="EX.........."/></label>
  <button onclick="deposit()">Chuyển vào tài khoản tiền khách</button>
  <p id="note"></p>
  <h2>Sổ ngân hàng</h2>
  <pre id="state">đang đọc…</pre>
  <script>
    async function refresh() {
      const res = await fetch('/ui/state');
      document.getElementById('state').textContent = JSON.stringify(await res.json(), null, 2);
    }
    async function openAccount() {
      await fetch('/ui/accounts', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({
        account_number: openNumber.value, name: openName.value, balance: openBalance.value
      })});
      await refresh();
    }
    async function deposit() {
      const res = await fetch('/ui/deposit', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({
        from_account: from.value, amount: amount.value, narrative: memo.value, purpose: 'client'
      })});
      document.getElementById('note').textContent = res.ok ? 'Đã ghi sao kê. fiatd sẽ đọc trong vài giây.' : await res.text();
      await refresh();
    }
    refresh();
    setInterval(refresh, 3000);
  </script>
</body>
</html>
"#;
