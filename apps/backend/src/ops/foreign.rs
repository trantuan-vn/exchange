//! Foreign-book seal, arm, local tax, and liquidity permits.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::venue;

use super::pilot::accept_fixture;

fn raised(error: sqlx::Error) -> ExchangeError {
    ExchangeError::from_raised(error)
}

fn paired(a: &[String], b: &[String], left: &str, right: &str) -> bool {
    (a.iter().any(|role| role == left) && b.iter().any(|role| role == right))
        || (a.iter().any(|role| role == right) && b.iter().any(|role| role == left))
}

async fn roles(db: &Db, actor_a: Uuid, actor_b: Uuid, left: &str, right: &str) -> Result<()> {
    if actor_a == actor_b {
        return Err(ExchangeError::SelfApproval);
    }
    let a = super::role_names(db, actor_a).await?;
    let b = super::role_names(db, actor_b).await?;
    if paired(&a, &b, left, right) {
        Ok(())
    } else {
        Err(ExchangeError::RoleForbidden)
    }
}

pub async fn seal(
    db: &Db,
    actor_a: Uuid,
    actor_b: Uuid,
    profile: Option<SealProfile>,
) -> Result<serde_json::Value> {
    let target = venue::id().to_string();
    roles(db, actor_a, actor_b, "legal", "engineering").await?;
    let (quote, kind, decimals, region, years) = match profile {
        None => (None, None, None, None, None),
        Some(profile) => (
            Some(profile.quote_ticker),
            Some(profile.quote_kind),
            Some(profile.quote_decimals),
            Some(profile.data_region),
            Some(profile.retention_years),
        ),
    };
    let value: serde_json::Value =
        sqlx::query_scalar("SELECT venue_seal($1, $2, $3, $4, $5::quote_kind, $6, $7, $8)")
            .bind(&target)
            .bind(actor_a)
            .bind(actor_b)
            .bind(quote)
            .bind(kind)
            .bind(decimals)
            .bind(region)
            .bind(years)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)?;
    Ok(value)
}

pub struct SealProfile {
    pub quote_ticker: String,
    pub quote_kind: String,
    pub quote_decimals: i32,
    pub data_region: String,
    pub retention_years: i32,
}

pub async fn record_authorization(
    db: &Db,
    actor_a: Uuid,
    actor_b: Uuid,
    license_ref: Option<&str>,
    region_attestation_ref: Option<&str>,
    cold_key_ref: Option<&str>,
    pentest_ref: Option<&str>,
    log_sink_ref: Option<&str>,
    fiat_rail_ref: Option<&str>,
    test_fixture: bool,
) -> Result<Uuid> {
    roles(db, actor_a, actor_b, "legal", "engineering").await?;
    if test_fixture && !accept_fixture() {
        return Err(ExchangeError::ForeignBlocked {
            message: "license".into(),
        });
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO foreign_authorizations (
            venue_id, license_ref, region_attestation_ref, cold_key_ref, pentest_ref,
            log_sink_ref, fiat_rail_ref, test_fixture, actor_a, actor_b
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING id",
    )
    .bind(venue::id())
    .bind(license_ref)
    .bind(region_attestation_ref)
    .bind(cold_key_ref)
    .bind(pentest_ref)
    .bind(log_sink_ref)
    .bind(fiat_rail_ref)
    .bind(test_fixture)
    .bind(actor_a)
    .bind(actor_b)
    .fetch_one(&db.postgres)
    .await
    .map_err(raised)?;
    Ok(id)
}

pub async fn arm(db: &Db, actor_a: Uuid, actor_b: Uuid) -> Result<serde_json::Value> {
    roles(db, actor_a, actor_b, "legal", "engineering").await?;
    let value: serde_json::Value = sqlx::query_scalar("SELECT foreign_arm($1, $2, $3, $4)")
        .bind(venue::id())
        .bind(actor_a)
        .bind(actor_b)
        .bind(accept_fixture())
        .fetch_one(&db.postgres)
        .await
        .map_err(raised)?;
    Ok(value)
}

pub async fn tax_policy(
    db: &Db,
    actor_a: Uuid,
    actor_b: Uuid,
    bps: i32,
    effective_at: DateTime<Utc>,
) -> Result<Uuid> {
    roles(db, actor_a, actor_b, "legal", "reconciliation").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO tax_policies (venue_id, bps, effective_at, actor_a, actor_b)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(venue::id())
    .bind(bps)
    .bind(effective_at)
    .bind(actor_a)
    .bind(actor_b)
    .fetch_one(&db.postgres)
    .await
    .map_err(raised)?;
    Ok(id)
}

pub async fn liquidity_permit(
    db: &Db,
    actor_a: Uuid,
    actor_b: Uuid,
    mode: &str,
    license_clause_ref: &str,
    effective_at: DateTime<Utc>,
) -> Result<Uuid> {
    roles(db, actor_a, actor_b, "legal", "market").await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO liquidity_permits (venue_id, mode, license_clause_ref, effective_at, actor_a, actor_b)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(venue::id())
    .bind(mode)
    .bind(license_clause_ref)
    .bind(effective_at)
    .bind(actor_a)
    .bind(actor_b)
    .fetch_one(&db.postgres)
    .await
    .map_err(raised)?;
    Ok(id)
}

pub async fn local_report(db: &Db, month: &str) -> Result<serde_json::Value> {
    let regime: String = sqlx::query_scalar("SELECT regime::text FROM venues WHERE id = $1")
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
    if regime != "licensed_foreign" {
        return Err(ExchangeError::RegimeReport);
    }
    let (start, end, month_date) = month_bounds(month)?;
    let matched: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM trades t
         JOIN markets m ON m.id = t.market_id
         WHERE m.venue_id = $1 AND t.timestamp >= $2 AND t.timestamp < $3",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_one(&db.postgres)
    .await?;
    let quote_amount: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(t.quote_amount), 0)::text FROM trades t
         JOIN markets m ON m.id = t.market_id
         WHERE m.venue_id = $1 AND t.timestamp >= $2 AND t.timestamp < $3",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_one(&db.postgres)
    .await?;
    let house_slices: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM trades t
         JOIN markets m ON m.id = t.market_id
         WHERE m.venue_id = $1 AND t.timestamp >= $2 AND t.timestamp < $3
           AND (
             EXISTS (SELECT 1 FROM accounts a WHERE a.id = t.buyer_account_id AND a.kind = 'house')
             OR EXISTS (SELECT 1 FROM accounts a WHERE a.id = t.seller_account_id AND a.kind = 'house')
           )",
    )
    .bind(venue::id())
    .bind(start)
    .bind(end)
    .fetch_one(&db.postgres)
    .await?;
    let mut body = serde_json::json!({
        "venue_id": venue::id(),
        "month": month,
        "matched_orders": matched,
        "quote_amount": quote_amount,
        "house_slices": house_slices,
    });
    let bytes =
        serde_json::to_vec(&body).map_err(|error| ExchangeError::Internal(error.to_string()))?;
    let hash = super::export::sha256(&bytes);
    body["content_sha256"] = serde_json::Value::String(hex::encode(&hash));
    sqlx::query(
        "INSERT INTO local_reports (venue_id, month, body, content_sha256) VALUES ($1, $2, $3, $4)",
    )
    .bind(venue::id())
    .bind(month_date)
    .bind(&body)
    .bind(hash.as_slice())
    .execute(&db.postgres)
    .await?;
    Ok(body)
}

fn month_bounds(month: &str) -> Result<(DateTime<Utc>, DateTime<Utc>, NaiveDate)> {
    let date = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").map_err(|_| {
        ExchangeError::InvalidParameter {
            message: "month".into(),
        }
    })?;
    let start = date.and_hms_opt(0, 0, 0).expect("midnight").and_utc();
    let next = if date.month() == 12 {
        NaiveDate::from_ymd_opt(date.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(date.year(), date.month() + 1, 1)
    }
    .expect("month");
    let end = next.and_hms_opt(0, 0, 0).expect("midnight").and_utc();
    Ok((start, end, date))
}
