//! Statement sources for `fiatd`. Staff pick one kind; the JSON line shape stays the same
//! so a later bank only needs a new URL and token.

use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use sqlx::Row;

use super::{venue_account_number, StatementLine, VENUE_BANK_PURPOSES};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::kyc::PiiKeys;

const PURPOSES: [&str; 3] = VENUE_BANK_PURPOSES;

#[derive(Debug, Clone)]
pub struct FeedConfig {
    pub kind: String,
    pub base_url: Option<String>,
    pub file_inbox: Option<String>,
    pub file_outbox: Option<String>,
    pub file_done: Option<String>,
    pub participant_id: Option<String>,
    pub credential: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireLine {
    bank_ref: String,
    amount: String,
    narrative: String,
    #[serde(default)]
    counterparty_account: Option<String>,
    #[serde(default)]
    counterparty_name: Option<String>,
    #[serde(default)]
    reported_balance: Option<String>,
    #[serde(default)]
    outcome: Option<String>,
}

#[derive(Debug, Deserialize)]
struct StatementPage {
    #[serde(default)]
    lines: Vec<WireLine>,
    #[serde(default)]
    next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FileBatch {
    purpose: String,
    #[serde(default)]
    lines: Vec<WireLine>,
}

pub fn http() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("fiat http client")
    })
}

pub async fn load_config(db: &Db, keys: &PiiKeys) -> Result<Option<FeedConfig>> {
    let row = sqlx::query(
        "SELECT kind, base_url, file_inbox, file_outbox, file_done, participant_id, credential_ciphertext
         FROM fiat_feed_configs WHERE venue_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(crate::venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let credential = match row.try_get::<Option<Vec<u8>>, _>("credential_ciphertext")? {
        Some(bytes) if !bytes.is_empty() => Some(keys.open_string(&bytes)?),
        _ => None,
    };
    Ok(Some(FeedConfig {
        kind: row.try_get("kind")?,
        base_url: row.try_get("base_url")?,
        file_inbox: row.try_get("file_inbox")?,
        file_outbox: row.try_get("file_outbox")?,
        file_done: row.try_get("file_done")?,
        participant_id: row.try_get("participant_id")?,
        credential,
    }))
}

pub async fn fetch_live(db: &Db) -> Result<Vec<(String, StatementLine)>> {
    let keys = crate::kyc::keys()?;
    let Some(config) = load_config(db, &keys).await? else {
        return Ok(Vec::new());
    };
    match config.kind.as_str() {
        "bank_api" => fetch_bank_api(db, &keys, &config).await,
        "napas" => fetch_napas(db, &keys, &config).await,
        "file" => fetch_files(db, &config).await,
        _ => Ok(Vec::new()),
    }
}

async fn fetch_bank_api(
    db: &Db,
    keys: &PiiKeys,
    config: &FeedConfig,
) -> Result<Vec<(String, StatementLine)>> {
    let base = config
        .base_url
        .as_deref()
        .ok_or(ExchangeError::FiatIncomplete)?;
    let token = config
        .credential
        .as_deref()
        .ok_or(ExchangeError::FiatIncomplete)?;
    let mut out = Vec::new();
    for purpose in PURPOSES {
        let account = venue_account_number(db, keys, purpose).await?;
        let cursor = read_cursor(db, purpose).await?;
        let url = format!(
            "{}/v1/accounts/{purpose}/statements?after={}&account={}",
            base.trim_end_matches('/'),
            urlencoding_lite(&cursor),
            urlencoding_lite(&account)
        );
        let page = get_json::<StatementPage>(&url, token).await?;
        for line in page.lines {
            out.push((purpose.to_string(), parse_line(line)?));
        }
        if let Some(next) = page.next_cursor.filter(|value| !value.is_empty()) {
            write_cursor(db, purpose, &next).await?;
        }
    }
    Ok(out)
}

async fn fetch_napas(
    db: &Db,
    keys: &PiiKeys,
    config: &FeedConfig,
) -> Result<Vec<(String, StatementLine)>> {
    let base = config
        .base_url
        .as_deref()
        .ok_or(ExchangeError::FiatIncomplete)?;
    let token = config
        .credential
        .as_deref()
        .ok_or(ExchangeError::FiatIncomplete)?;
    let participant = config
        .participant_id
        .as_deref()
        .ok_or(ExchangeError::FiatIncomplete)?;
    let mut out = Vec::new();
    for purpose in PURPOSES {
        let account = venue_account_number(db, keys, purpose).await?;
        let cursor = read_cursor(db, purpose).await?;
        let url = format!("{}/napas/v2/statement", base.trim_end_matches('/'));
        let page = post_json::<StatementPage>(
            &url,
            token,
            &serde_json::json!({
                "participant_id": participant,
                "account_purpose": purpose,
                "account": account,
                "after": cursor,
            }),
        )
        .await?;
        for line in page.lines {
            out.push((purpose.to_string(), parse_line(line)?));
        }
        if let Some(next) = page.next_cursor.filter(|value| !value.is_empty()) {
            write_cursor(db, purpose, &next).await?;
        }
    }
    Ok(out)
}

async fn fetch_files(db: &Db, config: &FeedConfig) -> Result<Vec<(String, StatementLine)>> {
    let inbox = PathBuf::from(
        config
            .file_inbox
            .as_deref()
            .ok_or(ExchangeError::FiatIncomplete)?,
    );
    let done = PathBuf::from(
        config
            .file_done
            .as_deref()
            .ok_or(ExchangeError::FiatIncomplete)?,
    );
    tokio::fs::create_dir_all(&inbox).await.map_err(io_error)?;
    tokio::fs::create_dir_all(&done).await.map_err(io_error)?;
    let mut names = Vec::new();
    let mut dir = tokio::fs::read_dir(&inbox).await.map_err(io_error)?;
    while let Some(entry) = dir.next_entry().await.map_err(io_error)? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if name.ends_with(".json") || name.ends_with(".csv") {
            names.push(name);
        }
    }
    names.sort();
    let mut out = Vec::new();
    for name in names {
        if file_seen(db, &name).await? {
            continue;
        }
        let path = inbox.join(&name);
        let body = tokio::fs::read_to_string(&path).await.map_err(io_error)?;
        let batches = if name.ends_with(".csv") {
            parse_csv(&body)?
        } else {
            parse_json_file(&body)?
        };
        for (purpose, line) in batches {
            out.push((purpose, line));
        }
        mark_file(db, &name).await?;
        let dest = done.join(&name);
        if tokio::fs::rename(&path, &dest).await.is_err() {
            let _ = tokio::fs::copy(&path, &dest).await;
            let _ = tokio::fs::remove_file(&path).await;
        }
    }
    Ok(out)
}

pub async fn submit_http_payout(
    config: &FeedConfig,
    path: &str,
    body: &serde_json::Value,
) -> Result<String> {
    let base = config
        .base_url
        .as_deref()
        .ok_or(ExchangeError::FiatIncomplete)?;
    let token = config
        .credential
        .as_deref()
        .ok_or(ExchangeError::FiatIncomplete)?;
    let url = format!("{}{path}", base.trim_end_matches('/'));
    let reply: serde_json::Value = post_json(&url, token, body).await?;
    Ok(reply
        .get("rail_ref")
        .and_then(|value| value.as_str())
        .unwrap_or("accepted")
        .to_string())
}

pub async fn write_payout_file(
    config: &FeedConfig,
    name: &str,
    body: &serde_json::Value,
) -> Result<()> {
    let outbox = PathBuf::from(
        config
            .file_outbox
            .as_deref()
            .ok_or(ExchangeError::FiatIncomplete)?,
    );
    tokio::fs::create_dir_all(&outbox).await.map_err(io_error)?;
    let path = outbox.join(name);
    tokio::fs::write(&path, serde_json::to_vec_pretty(body).unwrap_or_default())
        .await
        .map_err(io_error)?;
    Ok(())
}

async fn get_json<T: for<'de> Deserialize<'de>>(url: &str, token: &str) -> Result<T> {
    let response = http()
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(http_error)?;
    read_json(response).await
}

async fn post_json<T: for<'de> Deserialize<'de>>(
    url: &str,
    token: &str,
    body: &serde_json::Value,
) -> Result<T> {
    let response = http()
        .post(url)
        .bearer_auth(token)
        .json(body)
        .send()
        .await
        .map_err(http_error)?;
    read_json(response).await
}

async fn read_json<T: for<'de> Deserialize<'de>>(response: reqwest::Response) -> Result<T> {
    let status = response.status();
    let text = response.text().await.map_err(http_error)?;
    if !status.is_success() {
        return Err(ExchangeError::Internal(format!("bank feed HTTP {status}")));
    }
    serde_json::from_str(&text).map_err(|error| ExchangeError::Internal(error.to_string()))
}

fn parse_line(line: WireLine) -> Result<StatementLine> {
    let amount = line
        .amount
        .trim()
        .parse::<i128>()
        .map_err(|_| ExchangeError::InvalidAmount)?;
    let reported_balance = match line.reported_balance.as_deref().map(str::trim) {
        Some("") | None => None,
        Some(raw) => Some(
            raw.parse::<i128>()
                .map_err(|_| ExchangeError::InvalidAmount)?,
        ),
    };
    Ok(StatementLine {
        bank_ref: line.bank_ref,
        amount,
        narrative: line.narrative,
        counterparty_account: line.counterparty_account,
        counterparty_name: line.counterparty_name,
        reported_balance,
        outcome: line.outcome,
    })
}

pub fn parse_json_file(body: &str) -> Result<Vec<(String, StatementLine)>> {
    if let Ok(batch) = serde_json::from_str::<FileBatch>(body) {
        return lines_for_purpose(&batch.purpose, batch.lines);
    }
    if let Ok(batches) = serde_json::from_str::<Vec<FileBatch>>(body) {
        let mut out = Vec::new();
        for batch in batches {
            out.extend(lines_for_purpose(&batch.purpose, batch.lines)?);
        }
        return Ok(out);
    }
    Err(ExchangeError::InvalidParameter {
        message: "statement file must be a purpose batch".to_string(),
    })
}

pub fn parse_csv(body: &str) -> Result<Vec<(String, StatementLine)>> {
    let mut out = Vec::new();
    for (index, raw) in body.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if index == 0 && line.to_ascii_lowercase().starts_with("purpose,") {
            continue;
        }
        let cols: Vec<&str> = line.split(',').map(str::trim).collect();
        if cols.len() < 4 {
            return Err(ExchangeError::InvalidParameter {
                message: "statement csv needs purpose,bank_ref,amount,narrative".to_string(),
            });
        }
        out.push((
            cols[0].to_string(),
            parse_line(WireLine {
                bank_ref: cols[1].to_string(),
                amount: cols[2].to_string(),
                narrative: cols[3].to_string(),
                counterparty_account: cols.get(4).filter(|v| !v.is_empty()).map(|v| v.to_string()),
                counterparty_name: cols.get(5).filter(|v| !v.is_empty()).map(|v| v.to_string()),
                reported_balance: cols.get(6).filter(|v| !v.is_empty()).map(|v| v.to_string()),
                outcome: cols.get(7).filter(|v| !v.is_empty()).map(|v| v.to_string()),
            })?,
        ));
    }
    Ok(out)
}

fn lines_for_purpose(purpose: &str, lines: Vec<WireLine>) -> Result<Vec<(String, StatementLine)>> {
    if !PURPOSES.contains(&purpose) {
        return Err(ExchangeError::InvalidParameter {
            message: "purpose must be client, fee_tax, or house".to_string(),
        });
    }
    let mut out = Vec::new();
    for line in lines {
        out.push((purpose.to_string(), parse_line(line)?));
    }
    Ok(out)
}

async fn read_cursor(db: &Db, purpose: &str) -> Result<String> {
    let cursor: Option<String> = sqlx::query_scalar(
        "SELECT cursor FROM fiat_feed_cursors WHERE venue_id = $1 AND purpose = $2",
    )
    .bind(crate::venue::id())
    .bind(purpose)
    .fetch_optional(&db.postgres)
    .await?;
    Ok(cursor.unwrap_or_default())
}

async fn write_cursor(db: &Db, purpose: &str, cursor: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO fiat_feed_cursors (venue_id, purpose, cursor) VALUES ($1, $2, $3)
         ON CONFLICT (venue_id, purpose) DO UPDATE SET cursor = EXCLUDED.cursor, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(crate::venue::id())
    .bind(purpose)
    .bind(cursor)
    .execute(&db.postgres)
    .await?;
    Ok(())
}

async fn file_seen(db: &Db, name: &str) -> Result<bool> {
    let seen: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM fiat_feed_files WHERE venue_id = $1 AND file_name = $2)",
    )
    .bind(crate::venue::id())
    .bind(name)
    .fetch_one(&db.postgres)
    .await?;
    Ok(seen)
}

async fn mark_file(db: &Db, name: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO fiat_feed_files (venue_id, file_name) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(crate::venue::id())
    .bind(name)
    .execute(&db.postgres)
    .await?;
    Ok(())
}

fn urlencoding_lite(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' => c.to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

fn io_error(error: std::io::Error) -> ExchangeError {
    ExchangeError::Internal(error.to_string())
}

fn http_error(error: reqwest::Error) -> ExchangeError {
    ExchangeError::Internal(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_batch_and_csv_parse() {
        let json = r#"{"purpose":"client","lines":[{"bank_ref":"R1","amount":"1000","narrative":"nap EXABC","counterparty_account":"0123","counterparty_name":"NGUYEN VAN A"}]}"#;
        let rows = parse_json_file(json).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "client");
        assert_eq!(rows[0].1.amount, 1000);

        let csv = "purpose,bank_ref,amount,narrative,counterparty_account,counterparty_name\nclient,R2,-500,chi WDABC,0123,";
        let rows = parse_csv(csv).unwrap();
        assert_eq!(rows[0].1.amount, -500);
        assert_eq!(rows[0].1.bank_ref, "R2");
    }
}
