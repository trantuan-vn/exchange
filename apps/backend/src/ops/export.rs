//! Monthly report, ten-year retention files, licensing pack, and procedure hashes.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use sha2::{Digest, Sha256};
use sqlx::Row;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::venue;

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn procedure_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "risk" => "rui-ro-bao-mat.md",
        "issuance" => "phat-hanh.md",
        "custody" => "luu-ky.md",
        "trading" => "giao-dich-thanh-toan.md",
        "house" => "tu-doanh.md",
        "aml" => "phong-chong-rua-tien.md",
        "disclosure" => "cong-bo.md",
        "control" => "kiem-soat-noi-bo.md",
        "surveillance" => "giam-sat.md",
        "complaints" => "khieu-nai.md",
        _ => return None,
    })
}

pub fn procedure_public(code: &str) -> bool {
    matches!(
        code,
        "issuance" | "custody" | "trading" | "disclosure" | "complaints"
    )
}

pub fn procedure_path(code: &str) -> Option<PathBuf> {
    procedure_name(code).map(|name| repo_root().join("docs/ops/quy-trinh").join(name))
}

pub fn read_procedure(code: &str) -> Result<Vec<u8>> {
    let path = procedure_path(code).ok_or_else(|| ExchangeError::InvalidParameter {
        message: "unknown procedure".into(),
    })?;
    fs::read(&path).map_err(|error| ExchangeError::Internal(error.to_string()))
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// Latest issued body hash must match the file. No issued row is not a mismatch.
pub async fn procedures_check(db: &Db) -> Result<()> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (code) code, body_sha256
         FROM procedure_versions
         WHERE venue_id = $1 AND status = 'issued'
         ORDER BY code, created_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    for row in rows {
        let code: String = row.get("code");
        let stored: Vec<u8> = row.get("body_sha256");
        let body = read_procedure(&code)?;
        if stored.as_slice() != sha256(&body) {
            return Err(ExchangeError::InvalidParameter {
                message: format!("procedure {code} hash differs from the file"),
            });
        }
    }
    Ok(())
}

pub fn ensure_outside_worktree(out: &Path) -> Result<()> {
    let root = repo_root().canonicalize().unwrap_or_else(|_| repo_root());
    let candidate = if out.exists() {
        out.canonicalize().unwrap_or_else(|_| out.to_path_buf())
    } else if let Some(parent) = out.parent() {
        if parent.as_os_str().is_empty() {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(out)
        } else if parent.exists() {
            parent
                .canonicalize()
                .unwrap_or_else(|_| parent.to_path_buf())
                .join(out.file_name().unwrap_or_default())
        } else {
            parent
                .to_path_buf()
                .join(out.file_name().unwrap_or_default())
        }
    } else {
        out.to_path_buf()
    };
    if candidate.starts_with(&root) {
        return Err(ExchangeError::InvalidParameter {
            message: "destination is inside the worktree".into(),
        });
    }
    Ok(())
}

fn month_window(month: &str) -> Result<(DateTime<Utc>, DateTime<Utc>, NaiveDate)> {
    let mut parts = month.split('-');
    let year: i32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| ExchangeError::InvalidParameter {
            message: "month is YYYY-MM".into(),
        })?;
    let mon: u32 = parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| ExchangeError::InvalidParameter {
            message: "month is YYYY-MM".into(),
        })?;
    let offset = FixedOffset::east_opt(7 * 3600).expect("offset");
    let start = offset
        .with_ymd_and_hms(year, mon, 1, 0, 0, 0)
        .single()
        .ok_or_else(|| ExchangeError::InvalidParameter {
            message: "month is not a date".into(),
        })?;
    let (next_year, next_mon) = if mon == 12 {
        (year + 1, 1)
    } else {
        (year, mon + 1)
    };
    let end = offset
        .with_ymd_and_hms(next_year, next_mon, 1, 0, 0, 0)
        .single()
        .ok_or_else(|| ExchangeError::InvalidParameter {
            message: "month is not a date".into(),
        })?;
    Ok((
        start.with_timezone(&Utc),
        end.with_timezone(&Utc),
        NaiveDate::from_ymd_opt(year, mon, 1).expect("date"),
    ))
}

pub async fn regulatory_report(db: &Db, month: &str, out: &Path) -> Result<serde_json::Value> {
    let regime: String = sqlx::query_scalar("SELECT regime::text FROM venues WHERE id = $1")
        .bind(crate::venue::id())
        .fetch_one(&db.postgres)
        .await?;
    if regime == "licensed_foreign" {
        return Err(ExchangeError::RegimeReport);
    }
    ensure_outside_worktree(out)?;
    let (start, end, month_date) = month_window(month)?;
    let body = build_report(db, month, start, end).await?;
    let bytes =
        serde_json::to_vec(&body).map_err(|error| ExchangeError::Internal(error.to_string()))?;
    let hash = sha256(&bytes);
    let existing: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT content_sha256 FROM regulatory_reports
         WHERE venue_id = $1 AND month = $2
         ORDER BY version DESC LIMIT 1",
    )
    .bind(venue::id())
    .bind(month_date)
    .fetch_optional(&db.postgres)
    .await?;
    if existing.as_deref() != Some(hash.as_slice()) {
        let version: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM regulatory_reports WHERE venue_id = $1 AND month = $2",
        )
        .bind(venue::id())
        .bind(month_date)
        .fetch_one(&db.postgres)
        .await?;
        sqlx::query(
            "INSERT INTO regulatory_reports (venue_id, month, version, content_sha256) VALUES ($1, $2, $3, $4)",
        )
        .bind(venue::id())
        .bind(month_date)
        .bind(version)
        .bind(hash.as_slice())
        .execute(&db.postgres)
        .await?;
    }
    fs::create_dir_all(out).map_err(|error| ExchangeError::Internal(error.to_string()))?;
    fs::write(out.join(format!("{month}.json")), &bytes)
        .map_err(|error| ExchangeError::Internal(error.to_string()))?;
    Ok(body)
}

async fn build_report(
    db: &Db,
    month: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<serde_json::Value> {
    let markets = sqlx::query(
        "SELECT m.id, m.status::text AS status, m.quote_ticker,
                (SELECT COUNT(*) FROM trades t WHERE t.market_id = m.id AND t.timestamp >= $2 AND t.timestamp < $3) AS trades,
                (SELECT COALESCE(SUM(quote_amount), 0)::text FROM trades t WHERE t.market_id = m.id AND t.timestamp >= $2 AND t.timestamp < $3) AS quote,
                (SELECT COALESCE(SUM(buyer_fee + seller_fee), 0)::text FROM trades t WHERE t.market_id = m.id AND t.timestamp >= $2 AND t.timestamp < $3) AS fee,
                (SELECT COALESCE(SUM(tax_amount), 0)::text FROM trades t WHERE t.market_id = m.id AND t.timestamp >= $2 AND t.timestamp < $3) AS tax
         FROM markets m WHERE m.venue_id = $1 ORDER BY m.id",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_all(&db.postgres)
    .await?;
    let mut market_rows = Vec::new();
    for market in markets {
        let id: String = market.get("id");
        let prices = sqlx::query(
            "SELECT price::text AS price FROM trades WHERE market_id = $1 AND timestamp >= $2 AND timestamp < $3 ORDER BY timestamp, id",
        )
        .bind(&id)
        .bind(start)
        .bind(end)
        .fetch_all(&db.postgres)
        .await?;
        let nums: Vec<u128> = prices
            .iter()
            .filter_map(|row| row.get::<String, _>("price").parse().ok())
            .collect();
        let quote_ticker: String = market.get("quote_ticker");
        market_rows.push(serde_json::json!({
            "market_id": id,
            "status": market.get::<String, _>("status"),
            "trades": market.get::<i64, _>("trades").to_string(),
            "quote_amount": market.get::<String, _>("quote"),
            "fees": [{ "token": quote_ticker, "amount": market.get::<String, _>("fee") }],
            "tax_amount": market.get::<String, _>("tax"),
            "first": nums.first().map(|n| n.to_string()),
            "last": nums.last().map(|n| n.to_string()),
            "high": nums.iter().max().map(|n| n.to_string()),
            "low": nums.iter().min().map(|n| n.to_string()),
        }));
    }
    let accounts = sqlx::query(
        "SELECT status::text AS status, COUNT(*) AS n FROM accounts WHERE venue_id = $1 GROUP BY status",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let by_status: Vec<_> = accounts
        .iter()
        .map(|row| {
            serde_json::json!({
                "status": row.get::<String, _>("status"),
                "count": row.get::<i64, _>("n").to_string()
            })
        })
        .collect();
    let approved: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM account_status_events e
         JOIN accounts a ON a.id = e.account_id
         WHERE a.venue_id = $1 AND e.status = 'approved' AND e.at >= $2 AND e.at < $3",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_one(&db.postgres)
    .await?;
    let procedures = sqlx::query(
        "SELECT DISTINCT ON (code) code, status, encode(body_sha256, 'hex') AS hash
         FROM procedure_versions WHERE venue_id = $1
         ORDER BY code, created_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let procedure_rows: Vec<_> = procedures
        .iter()
        .map(|row| {
            serde_json::json!({
                "code": row.get::<String, _>("code"),
                "status": row.get::<String, _>("status"),
                "body_sha256": row.get::<String, _>("hash"),
            })
        })
        .collect();
    let alerts = sqlx::query(
        "SELECT rule, COUNT(*) AS n,
                COUNT(*) FILTER (WHERE NOT EXISTS (
                    SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = surveillance_alerts.id
                )) AS open
         FROM surveillance_alerts WHERE venue_id = $1 GROUP BY rule",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let alert_rows: Vec<_> = alerts
        .iter()
        .map(|row| {
            serde_json::json!({
                "rule": row.get::<String, _>("rule"),
                "count": row.get::<i64, _>("n").to_string(),
                "open": row.get::<i64, _>("open").to_string(),
            })
        })
        .collect();
    let flow = sqlx::query(
        "SELECT kind, token, status, COUNT(*) AS n, COALESCE(SUM(amount), 0)::text AS amount
         FROM (
            SELECT 'deposit'::text AS kind, token_ticker AS token, status::text AS status, amount
            FROM chain_transfers
            WHERE venue_id = $1 AND created_at >= $2 AND created_at < $3
            UNION ALL
            SELECT 'fiat_deposit', token_ticker, 'credited', credit
            FROM ledger_entries
            WHERE venue_id = $1 AND business_code = 'fiat_credit' AND account = 'client_available'
              AND created_at >= $2 AND created_at < $3
            UNION ALL
            SELECT 'withdrawal', token_ticker, status::text, amount
            FROM withdrawal_requests
            WHERE venue_id = $1 AND created_at >= $2 AND created_at < $3
         ) rows
         GROUP BY kind, token, status
         ORDER BY kind, token, status",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_all(&db.postgres)
    .await?;
    let deposits_withdrawals: Vec<_> = flow
        .iter()
        .map(|row| {
            serde_json::json!({
                "kind": row.get::<String, _>("kind"),
                "token": row.get::<String, _>("token"),
                "status": row.get::<String, _>("status"),
                "count": row.get::<i64, _>("n").to_string(),
                "amount": row.get::<String, _>("amount"),
            })
        })
        .collect();
    let recon_dirty: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reconciliations WHERE venue_id = $1 AND NOT clean AND at >= $2 AND at < $3",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_one(&db.postgres)
    .await?;
    let incident_rows = sqlx::query(
        "SELECT i.id, i.level, i.customer_impact,
                (SELECT d.id FROM disclosures d WHERE d.incident_id = i.id AND d.kind = 'incident' ORDER BY d.published_at LIMIT 1) AS disclosure_id,
                EXISTS (
                    SELECT 1 FROM incident_events e
                    WHERE e.incident_id = i.id AND e.kind = 'below_threshold'
                ) AS below_threshold
         FROM incidents i
         WHERE i.venue_id = $1 AND i.level IN ('S1', 'S2') AND i.opened_at >= $2 AND i.opened_at < $3
         ORDER BY i.opened_at, i.id",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_all(&db.postgres)
    .await?;
    let incidents: Vec<_> = incident_rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "level": row.get::<String, _>("level"),
                "customer_impact": row.get::<bool, _>("customer_impact"),
                "disclosure_id": row.get::<Option<Uuid>, _>("disclosure_id"),
                "below_threshold": row.get::<bool, _>("below_threshold"),
            })
        })
        .collect();
    let listing_rows = sqlx::query(
        "SELECT e.market_id, e.status::text AS status, n.reference
         FROM market_status_events e
         JOIN markets m ON m.id = e.market_id
         LEFT JOIN listing_notices n ON n.market_id = e.market_id
         WHERE m.venue_id = $1 AND e.at >= $2 AND e.at < $3
         ORDER BY e.id",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_all(&db.postgres)
    .await?;
    let listing_changes: Vec<_> = listing_rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "market_id": row.get::<String, _>("market_id"),
                "status": row.get::<String, _>("status"),
                "reference": row.get::<Option<String>, _>("reference"),
            })
        })
        .collect();
    let house_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM accounts WHERE venue_id = $1 AND kind = 'house'")
            .bind(venue::id())
            .fetch_optional(&db.postgres)
            .await?;
    let house_enabled: bool = sqlx::query_scalar(
        "SELECT COALESCE(house_enabled, FALSE) FROM venue_controls WHERE venue_id = $1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?
    .unwrap_or(false);
    Ok(serde_json::json!({
        "venue_id": venue::id(),
        "month": month,
        "generated_at": end.to_rfc3339(),
        "house": { "account_id": house_id, "enabled": house_enabled },
        "markets": market_rows,
        "accounts_by_status": by_status,
        "approved_in_month": approved.to_string(),
        "issuance": [],
        "procedures": procedure_rows,
        "alerts": alert_rows,
        "deposits_withdrawals": deposits_withdrawals,
        "recon_dirty": recon_dirty.to_string(),
        "incidents": incidents,
        "listing_changes": listing_changes,
    }))
}

const RETENTION_FILES: [&str; 10] = [
    "giao-dich.jsonl",
    "nguoi-khoi-tao.jsonl",
    "nguoi-thu-huong.jsonl",
    "thiet-bi.jsonl",
    "dia-chi-ip.jsonl",
    "thong-tin-thiet-bi.jsonl",
    "ho-so-mo-tai-khoan.jsonl",
    "tai-khoan-ngan-hang.jsonl",
    "so-cai.jsonl",
    "nhat-ky.jsonl",
];

pub async fn retention_export(
    db: &Db,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    out: &Path,
) -> Result<serde_json::Value> {
    ensure_outside_worktree(out)?;
    fs::create_dir_all(out).map_err(|error| ExchangeError::Internal(error.to_string()))?;
    let venue_id = venue::id();
    let trades = sqlx::query(
        "SELECT t.id, t.price::text AS price, t.size::text AS size, t.buyer_account_id, t.seller_account_id, t.timestamp
         FROM trades t JOIN markets m ON m.id = t.market_id
         WHERE m.venue_id = $1 AND t.timestamp >= $2 AND t.timestamp < $3",
    )
    .bind(venue_id)
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(RETENTION_FILES[0]),
        trades.iter().map(|row| {
            serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "price": row.get::<String, _>("price"),
                "size": row.get::<String, _>("size"),
                "buyer_account_id": row.get::<Uuid, _>("buyer_account_id"),
                "seller_account_id": row.get::<Uuid, _>("seller_account_id"),
                "at": row.get::<DateTime<Utc>, _>("timestamp"),
            })
        }),
    )?;
    write_parties(db, out, from, to, "originator", RETENTION_FILES[1]).await?;
    write_parties(db, out, from, to, "beneficiary", RETENTION_FILES[2]).await?;
    let devices = sqlx::query(
        "SELECT d.account_id, encode(d.ua_hash, 'hex') AS ua_hash, d.last_seen_at, d.user_agent
         FROM devices d JOIN accounts a ON a.id = d.account_id
         WHERE a.venue_id = $1 AND d.last_seen_at >= $2 AND d.last_seen_at < $3",
    )
    .bind(venue_id)
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(RETENTION_FILES[3]),
        devices.iter().map(|row| {
            serde_json::json!({
                "account_id": row.get::<Uuid, _>("account_id"),
                "ua_hash": row.get::<String, _>("ua_hash"),
                "at": row.get::<DateTime<Utc>, _>("last_seen_at"),
            })
        }),
    )?;
    let ips = sqlx::query(
        "SELECT account_id, ip, created_at FROM sessions s
         WHERE EXISTS (SELECT 1 FROM accounts a WHERE a.id = s.account_id AND a.venue_id = $1)
           AND created_at >= $2 AND created_at < $3 AND ip IS NOT NULL",
    )
    .bind(venue_id)
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(RETENTION_FILES[4]),
        ips.iter().map(|row| {
            serde_json::json!({
                "account_id": row.get::<Uuid, _>("account_id"),
                "ip": row.get::<String, _>("ip"),
                "at": row.get::<DateTime<Utc>, _>("created_at"),
            })
        }),
    )?;
    write_rows(
        &out.join(RETENTION_FILES[5]),
        devices.iter().map(|row| {
            serde_json::json!({
                "account_id": row.get::<Uuid, _>("account_id"),
                "user_agent": row.get::<String, _>("user_agent"),
            })
        }),
    )?;
    let kyc = sqlx::query(
        "SELECT d.id, d.application_id, encode(d.plaintext_sha256, 'hex') AS hash
         FROM kyc_documents d JOIN accounts a ON a.id = d.account_id
         WHERE a.venue_id = $1 AND d.created_at >= $2 AND d.created_at < $3",
    )
    .bind(venue_id)
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(RETENTION_FILES[6]),
        kyc.iter().map(|row| {
            serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "application_id": row.get::<Option<Uuid>, _>("application_id"),
                "plaintext_sha256": row.get::<String, _>("hash"),
            })
        }),
    )?;
    let banks = sqlx::query(
        "SELECT id, kind, encode(account_ciphertext, 'base64') AS ciphertext
         FROM client_bank_accounts
         WHERE venue_id = $1 AND created_at >= $2 AND created_at < $3",
    )
    .bind(venue_id)
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(RETENTION_FILES[7]),
        banks.iter().map(|row| {
            serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "kind": row.get::<String, _>("kind"),
                "ciphertext": row.get::<String, _>("ciphertext"),
            })
        }),
    )?;
    let ledger = sqlx::query(
        "SELECT id, account::text AS account, owner_account_id, token_ticker,
                debit::text AS debit, credit::text AS credit, business_code, command_id, created_at
         FROM ledger_entries WHERE venue_id = $1 AND created_at >= $2 AND created_at < $3",
    )
    .bind(venue_id)
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(RETENTION_FILES[8]),
        ledger.iter().map(|row| {
            serde_json::json!({
                "id": row.get::<i64, _>("id"),
                "account": row.get::<String, _>("account"),
                "owner_account_id": row.get::<Option<Uuid>, _>("owner_account_id"),
                "token_ticker": row.get::<String, _>("token_ticker"),
                "debit": row.get::<String, _>("debit"),
                "credit": row.get::<String, _>("credit"),
                "business_code": row.get::<String, _>("business_code"),
                "command_id": row.get::<Uuid, _>("command_id"),
                "at": row.get::<DateTime<Utc>, _>("created_at"),
            })
        }),
    )?;
    let audit = sqlx::query(
        "SELECT id, actor_account_id, actor_staff_id, action, ip, detail, at
         FROM audit_log
         WHERE at >= $1 AND at < $2",
    )
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(RETENTION_FILES[9]),
        audit.iter().map(|row| {
            serde_json::json!({
                "id": row.get::<i64, _>("id"),
                "actor_account_id": row.get::<Option<Uuid>, _>("actor_account_id"),
                "actor_staff_id": row.get::<Option<Uuid>, _>("actor_staff_id"),
                "action": row.get::<String, _>("action"),
                "ip": row.get::<Option<String>, _>("ip"),
                "detail": row.get::<serde_json::Value, _>("detail"),
                "at": row.get::<DateTime<Utc>, _>("at"),
            })
        }),
    )?;
    let mut files = Vec::new();
    for name in RETENTION_FILES {
        let bytes = fs::read(out.join(name)).unwrap_or_default();
        let lines = bytes.iter().filter(|byte| **byte == b'\n').count();
        files.push(serde_json::json!({
            "file": name,
            "lines": lines,
            "sha256": hex::encode(sha256(&bytes)),
        }));
    }
    let manifest = serde_json::json!({ "files": files });
    fs::write(
        out.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
    )
    .map_err(|error| ExchangeError::Internal(error.to_string()))?;
    Ok(manifest)
}

async fn write_parties(
    db: &Db,
    out: &Path,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    role: &str,
    name: &str,
) -> Result<()> {
    let rows = sqlx::query(
        "SELECT p.id, encode(p.ciphertext, 'base64') AS ciphertext
         FROM transfer_parties p
         JOIN withdrawal_requests w ON w.id = p.withdrawal_id
         WHERE w.venue_id = $1 AND p.role = $2 AND p.created_at >= $3 AND p.created_at < $4",
    )
    .bind(venue::id())
    .bind(role)
    .bind(from)
    .bind(to)
    .fetch_all(&db.postgres)
    .await?;
    write_rows(
        &out.join(name),
        rows.iter().map(|row| {
            serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "ciphertext": row.get::<String, _>("ciphertext"),
            })
        }),
    )
}

fn write_rows(path: &Path, rows: impl Iterator<Item = serde_json::Value>) -> Result<()> {
    let mut body = String::new();
    for row in rows {
        body.push_str(&row.to_string());
        body.push('\n');
    }
    fs::write(path, body).map_err(|error| ExchangeError::Internal(error.to_string()))
}

pub async fn licensing_pack(db: &Db, out: &Path) -> Result<()> {
    ensure_outside_worktree(out)?;
    fs::create_dir_all(out).map_err(|error| ExchangeError::Internal(error.to_string()))?;
    let method = fs::read(repo_root().join("docs/ops/cap-do-4.md")).unwrap_or_default();
    if String::from_utf8_lossy(&method).contains("đạt cấp độ 4") {
        return Err(ExchangeError::InvalidParameter {
            message: "method file claims the assessment".into(),
        });
    }
    let auth = sqlx::query(
        "SELECT assessment_ref, pentest_ref, log_sink_ref, network_ref, cold_key_ref, test_fixture
         FROM operating_authorizations WHERE venue_id = $1
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    let gaps = if let Some(row) = &auth {
        serde_json::json!({
            "assessment_ref": row.get::<String, _>("assessment_ref"),
            "pentest_ref": row.get::<String, _>("pentest_ref"),
            "central_logging_ref": row.get::<String, _>("log_sink_ref"),
            "network_segmentation_ref": row.get::<String, _>("network_ref"),
            "hsm_or_cold_ref": row.get::<String, _>("cold_key_ref"),
            "hot_wallet_drill_ref": null,
            "test_fixture": row.get::<bool, _>("test_fixture")
        })
    } else {
        serde_json::json!({
            "assessment_ref": null,
            "pentest_ref": null,
            "central_logging_ref": null,
            "network_segmentation_ref": null,
            "hsm_or_cold_ref": null,
            "hot_wallet_drill_ref": null
        })
    };
    let gaps_bytes = serde_json::to_vec_pretty(&gaps).unwrap_or_default();
    if String::from_utf8_lossy(&gaps_bytes).contains("đạt cấp độ 4") {
        return Err(ExchangeError::InvalidParameter {
            message: "gaps claim the assessment".into(),
        });
    }
    fs::write(out.join("gaps.json"), &gaps_bytes)
        .map_err(|error| ExchangeError::Internal(error.to_string()))?;
    let mut procedures = Vec::new();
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
        if let Ok(body) = read_procedure(code) {
            procedures.push(serde_json::json!({
                "code": code,
                "sha256": hex::encode(sha256(&body)),
            }));
        }
    }
    let assessment_ref = auth
        .as_ref()
        .map(|row| row.get::<String, _>("assessment_ref"));
    let manifest = serde_json::json!({
        "assessment_ref": assessment_ref,
        "method_sha256": hex::encode(sha256(&method)),
        "procedures": procedures,
        "test_fixture": auth.as_ref().map(|row| row.get::<bool, _>("test_fixture")),
    });
    fs::write(
        out.join("pack.json"),
        serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
    )
    .map_err(|error| ExchangeError::Internal(error.to_string()))?;
    Ok(())
}
