//! Wave 1 staff reads and writes from spec 13 section 12.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sqlx::Row;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::errors::{ExchangeError, Result};
use crate::ops::{self, StaffSession};
use crate::AppState;

fn raised(error: sqlx::Error) -> ExchangeError {
    ExchangeError::from_raised(error)
}

async fn bearer(state: &AppState, headers: &HeaderMap) -> Result<StaffSession> {
    ops::staff_from_bearer(&state.db, headers).await
}

async fn role(state: &AppState, headers: &HeaderMap, name: &str) -> Result<StaffSession> {
    let session = bearer(state, headers).await?;
    ops::require_role(&session, name)?;
    Ok(session)
}

fn has(session: &StaffSession, role: &str) -> bool {
    session.roles.iter().any(|have| have == role)
}

fn page_limit(limit: Option<i64>) -> i64 {
    limit.unwrap_or(50).clamp(1, 200)
}

fn parse_time(value: Option<&str>) -> Result<Option<DateTime<Utc>>> {
    match value {
        None | Some("") => Ok(None),
        Some(value) => DateTime::parse_from_rfc3339(value)
            .map(|at| Some(at.with_timezone(&Utc)))
            .map_err(|_| ExchangeError::InvalidParameter {
                message: "timestamp must be RFC 3339".into(),
            }),
    }
}

fn reject_past(at: Option<DateTime<Utc>>) -> Result<DateTime<Utc>> {
    match at {
        None => Ok(Utc::now()),
        Some(at) if at < Utc::now() => Err(ExchangeError::EffectiveInPast),
        Some(at) => Ok(at),
    }
}

fn ops_reason_ok(reason: &str) -> Result<()> {
    if reason.is_empty() || reason.len() > 200 || has_nine_digits(reason) {
        return Err(ExchangeError::InvalidParameter {
            message:
                "reason is required, at most 200 characters, and cannot contain 9 digits in a row"
                    .into(),
        });
    }
    Ok(())
}

fn has_nine_digits(reason: &str) -> bool {
    let mut run = 0;
    for ch in reason.chars() {
        if ch.is_ascii_digit() {
            run += 1;
            if run >= 9 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

fn short_id(id: Option<Uuid>) -> Option<String> {
    id.map(|value| value.simple().to_string()[..8].to_string())
}

#[derive(Debug, Deserialize, Default, IntoParams)]
pub struct ListQuery {
    pub screening: Option<String>,
    pub status: Option<String>,
    pub rule: Option<String>,
    pub open: Option<bool>,
    pub action: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

#[utoipa::path(get, path = "/ops/withdrawals/{id}", responses((status = 200, description = "Withdrawal detail")), tag = "ops")]
pub async fn withdrawal_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "withdrawals").await?;
    let row = sqlx::query(
        "SELECT id, account_id, token_ticker, amount::text AS amount, destination, status::text AS status,
                approver_a, approver_b, created_at
         FROM withdrawal_requests WHERE id = $1 AND venue_id = $2",
    )
    .bind(id)
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?
    .ok_or(ExchangeError::NotFound)?;
    let destination: String = row.get("destination");
    let token: String = row.get("token_ticker");
    let any_case = crate::custody::adapter::ignores_case(&state.db, &token, &destination).await?;
    let screening: Option<String> = sqlx::query_scalar(
        "SELECT outcome::text FROM address_screenings
         WHERE venue_id = $1 AND token_ticker = $2
           AND (address = $3 OR ($4 AND lower(address) = lower($3)))
         ORDER BY at DESC LIMIT 1",
    )
    .bind(crate::venue::id())
    .bind(&token)
    .bind(&destination)
    .bind(any_case)
    .fetch_optional(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "id": row.get::<Uuid, _>("id"),
        "account_id": row.get::<Uuid, _>("account_id"),
        "token": token,
        "amount": row.get::<String, _>("amount"),
        "destination": destination,
        "status": row.get::<String, _>("status"),
        "approver_a": short_id(row.get("approver_a")),
        "approver_b": short_id(row.get("approver_b")),
        "created_at": row.get::<DateTime<Utc>, _>("created_at"),
        "address_screening": screening,
    })))
}

#[utoipa::path(get, path = "/ops/surveillance/{id}", responses((status = 200, description = "Alert detail")), tag = "ops")]
pub async fn alert_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "compliance").await?;
    let row = sqlx::query(
        "SELECT id, rule, window_start, created_at, detail
         FROM surveillance_alerts WHERE id = $1 AND venue_id = $2",
    )
    .bind(id)
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?
    .ok_or(ExchangeError::NotFound)?;
    let disposition = sqlx::query(
        "SELECT outcome, note, actor_staff_id, at FROM surveillance_dispositions
         WHERE alert_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(id)
    .fetch_optional(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "id": row.get::<Uuid, _>("id"),
        "rule": row.get::<String, _>("rule"),
        "window_start": row.get::<DateTime<Utc>, _>("window_start"),
        "created_at": row.get::<DateTime<Utc>, _>("created_at"),
        "detail": row.get::<serde_json::Value, _>("detail"),
        "disposition": disposition.map(|item| serde_json::json!({
            "outcome": item.get::<String, _>("outcome"),
            "note": item.get::<String, _>("note"),
            "actor_staff_id": item.get::<Uuid, _>("actor_staff_id"),
            "at": item.get::<DateTime<Utc>, _>("at"),
        })),
    })))
}

#[utoipa::path(get, path = "/ops/complaints/{id}", responses((status = 200, description = "Complaint detail")), tag = "ops")]
pub async fn complaint_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "support").await?;
    let row = sqlx::query(
        "SELECT c.id, c.code, c.subject, c.body, c.opened_at, c.account_id,
                (SELECT deadline_days FROM complaint_parameters
                 WHERE venue_id = c.venue_id AND effective_at <= c.opened_at
                 ORDER BY effective_at DESC LIMIT 1) AS deadline_days
         FROM complaints c WHERE c.id = $1 AND c.venue_id = $2",
    )
    .bind(id)
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?
    .ok_or(ExchangeError::NotFound)?;
    let events = sqlx::query(
        "SELECT kind, actor_staff_id, outcome, result, at FROM complaint_events
         WHERE complaint_id = $1 ORDER BY id",
    )
    .bind(id)
    .fetch_all(&state.db.postgres)
    .await?;
    let opened: DateTime<Utc> = row.get("opened_at");
    let days: Option<i32> = row.get("deadline_days");
    Ok(Json(serde_json::json!({
        "id": row.get::<Uuid, _>("id"),
        "code": row.get::<String, _>("code"),
        "subject": row.get::<String, _>("subject"),
        "body": row.get::<String, _>("body"),
        "opened_at": opened,
        "deadline_days": days,
        "due_at": days.map(|value| opened + chrono::Duration::days(i64::from(value))),
        "events": events.iter().map(|item| serde_json::json!({
            "kind": item.get::<String, _>("kind"),
            "actor_staff_id": item.get::<Uuid, _>("actor_staff_id"),
            "outcome": item.get::<Option<String>, _>("outcome"),
            "result": item.get::<Option<String>, _>("result"),
            "at": item.get::<DateTime<Utc>, _>("at"),
        })).collect::<Vec<_>>(),
    })))
}

#[utoipa::path(get, path = "/ops/markets/{id}", responses((status = 200, description = "Market detail")), tag = "ops")]
pub async fn market_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "market") && !has(&session, "legal") && !has(&session, "reconciliation") {
        return Err(ExchangeError::RoleForbidden);
    }
    let id = id.trim_start_matches('/').to_string();
    let market = state.db.get_market(&id).await?;
    let open_orders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE market_id = $1 AND status IN ('pending', 'partially_filled')",
    )
    .bind(&id)
    .fetch_one(&state.db.postgres)
    .await?;
    let halter: Option<Uuid> = sqlx::query_scalar(
        "SELECT actor_a FROM market_status_events WHERE market_id = $1 AND status = 'halt' ORDER BY id DESC LIMIT 1",
    )
    .bind(&id)
    .fetch_optional(&state.db.postgres)
    .await?;
    let circuit = sqlx::query(
        "SELECT band_bps, window_seconds, effective_at FROM circuit_breakers
         WHERE market_id = $1 AND effective_at <= NOW() ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(&id)
    .fetch_optional(&state.db.postgres)
    .await?;
    let risk = sqlx::query(
        "SELECT max_slippage_bps, effective_at FROM market_risk
         WHERE market_id = $1 AND effective_at <= NOW() ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(&id)
    .fetch_optional(&state.db.postgres)
    .await?;
    let param_history = sqlx::query(
        "SELECT tick_size::text AS tick_size, lot_size::text AS lot_size, min_size::text AS min_size,
                effective_at, actor_a, reason
         FROM market_param_events WHERE market_id = $1 ORDER BY effective_at DESC",
    )
    .bind(&id)
    .fetch_all(&state.db.postgres)
    .await?;
    let circuit_history = sqlx::query(
        "SELECT band_bps, window_seconds, effective_at, created_by
         FROM circuit_breakers WHERE market_id = $1 ORDER BY effective_at DESC",
    )
    .bind(&id)
    .fetch_all(&state.db.postgres)
    .await?;
    let risk_history = sqlx::query(
        "SELECT max_slippage_bps, effective_at, created_by
         FROM market_risk WHERE market_id = $1 ORDER BY effective_at DESC",
    )
    .bind(&id)
    .fetch_all(&state.db.postgres)
    .await?;
    let fee = sqlx::query(
        "SELECT maker_fee_bps, taker_fee_bps, vat_bps, effective_at FROM fee_schedules
         WHERE venue_id = $1 AND (market_id = $2 OR market_id IS NULL) AND effective_at <= NOW()
         ORDER BY market_id NULLS LAST, effective_at DESC LIMIT 1",
    )
    .bind(crate::venue::id())
    .bind(&id)
    .fetch_optional(&state.db.postgres)
    .await?;
    let notice: Option<Uuid> = market.listing_notice_id;
    let mut missing = Vec::new();
    if notice.is_none() {
        missing.push("listing_notice");
    } else if let Some(notice_id) = notice {
        for agency in ["mof", "mps", "sbv"] {
            let filed: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM listing_filings WHERE notice_id = $1 AND agency = $2)",
            )
            .bind(notice_id)
            .bind(agency)
            .fetch_one(&state.db.postgres)
            .await?;
            if !filed {
                missing.push(agency);
            }
        }
        let published: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM disclosures WHERE listing_notice_id = $1 AND kind = 'listing' AND published_at IS NOT NULL)",
        )
        .bind(notice_id)
        .fetch_one(&state.db.postgres)
        .await
        .unwrap_or(false);
        if !published {
            missing.push("listing_disclosure");
        }
    }
    let draft_blocker: Option<String> = sqlx::query_scalar("SELECT market_draft_blocker($1)")
        .bind(&id)
        .fetch_one(&state.db.postgres)
        .await?;
    Ok(Json(serde_json::json!({
        "id": market.id,
        "base": market.base_ticker,
        "quote": market.quote_ticker,
        "draft_blocker": draft_blocker,
        "status": market.status.as_str(),
        "investor_scope": market.investor_scope.as_str(),
        "tick_size": market.tick_size.to_string(),
        "lot_size": market.lot_size.to_string(),
        "min_size": market.min_size.to_string(),
        "max_slippage_bps": risk.as_ref().map(|row| row.get::<i32, _>("max_slippage_bps")).unwrap_or(market.max_slippage_bps),
        "open_orders": open_orders,
        "halted_by": halter,
        "circuit": circuit.map(|row| serde_json::json!({
            "band_bps": row.get::<i32, _>("band_bps"),
            "window_seconds": row.get::<i32, _>("window_seconds"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        })),
        "fee": fee.map(|row| serde_json::json!({
            "maker_fee_bps": row.get::<i32, _>("maker_fee_bps"),
            "taker_fee_bps": row.get::<i32, _>("taker_fee_bps"),
            "vat_bps": row.get::<i32, _>("vat_bps"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        })),
        "listing_missing": missing,
        "param_history": param_history.iter().map(|row| serde_json::json!({
            "tick_size": row.get::<String, _>("tick_size"),
            "lot_size": row.get::<String, _>("lot_size"),
            "min_size": row.get::<String, _>("min_size"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            "actor_a": row.get::<Option<Uuid>, _>("actor_a"),
            "reason": row.get::<Option<String>, _>("reason"),
        })).collect::<Vec<_>>(),
        "circuit_history": circuit_history.iter().map(|row| serde_json::json!({
            "band_bps": row.get::<i32, _>("band_bps"),
            "window_seconds": row.get::<i32, _>("window_seconds"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            "created_by": row.get::<Uuid, _>("created_by"),
        })).collect::<Vec<_>>(),
        "risk_history": risk_history.iter().map(|row| serde_json::json!({
            "max_slippage_bps": row.get::<i32, _>("max_slippage_bps"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            "created_by": row.get::<Uuid, _>("created_by"),
        })).collect::<Vec<_>>(),
    })))
}

#[utoipa::path(get, path = "/ops/assets", responses((status = 200, description = "Assets")), tag = "ops")]
pub async fn list_assets(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "market")
        && !has(&session, "reconciliation")
        && !has(&session, "legal")
        && !has(&session, "compliance")
        && !has(&session, "withdrawals")
    {
        return Err(ExchangeError::RoleForbidden);
    }
    let rows = sqlx::query(
        "SELECT t.ticker, t.decimals, t.name,
                c.credits_enabled, c.withdrawals_enabled,
                p.confirmations_credit, p.confirmations_final, p.dust_atoms::text AS dust,
                p.min_withdrawal_atoms::text AS min_withdrawal, p.effective_at
         FROM tokens t
         LEFT JOIN asset_controls c ON c.venue_id = $1 AND c.token_ticker = t.ticker
         LEFT JOIN LATERAL (
             SELECT * FROM asset_policies
             WHERE venue_id = $1 AND token_ticker = t.ticker AND effective_at <= NOW()
             ORDER BY effective_at DESC LIMIT 1
         ) p ON TRUE
         ORDER BY t.ticker",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "assets": rows.iter().map(|row| serde_json::json!({
            "ticker": row.get::<String, _>("ticker"),
            "decimals": row.get::<i32, _>("decimals"),
            "name": row.get::<String, _>("name"),
            "credits_enabled": row.get::<Option<bool>, _>("credits_enabled"),
            "withdrawals_enabled": row.get::<Option<bool>, _>("withdrawals_enabled"),
            "confirmations_credit": row.get::<Option<i32>, _>("confirmations_credit"),
            "confirmations_final": row.get::<Option<i32>, _>("confirmations_final"),
            "dust_atoms": row.get::<Option<String>, _>("dust"),
            "min_withdrawal_atoms": row.get::<Option<String>, _>("min_withdrawal"),
            "effective_at": row.get::<Option<DateTime<Utc>>, _>("effective_at"),
        })).collect::<Vec<_>>()
    })))
}

#[utoipa::path(get, path = "/ops/assets/{ticker}/policies", responses((status = 200, description = "Policy history")), tag = "ops")]
pub async fn asset_policies(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ticker): Path<String>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "market") && !has(&session, "reconciliation") && !has(&session, "legal") {
        return Err(ExchangeError::RoleForbidden);
    }
    let rows = sqlx::query(
        "SELECT id, confirmations_credit, confirmations_final, dust_atoms::text AS dust,
                min_withdrawal_atoms::text AS min_withdrawal, gas_atoms::text AS gas,
                hot_per_tx::text AS hot_per_tx, hot_daily::text AS hot_daily,
                warm_per_tx::text AS warm_per_tx, warm_daily::text AS warm_daily,
                account_per_tx::text AS account_per_tx, account_daily::text AS account_daily,
                announced_at, effective_at, opening, created_by
         FROM asset_policies WHERE venue_id = $1 AND token_ticker = $2
         ORDER BY effective_at DESC",
    )
    .bind(crate::venue::id())
    .bind(&ticker)
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "policies": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "confirmations_credit": row.get::<i32, _>("confirmations_credit"),
            "confirmations_final": row.get::<i32, _>("confirmations_final"),
            "dust_atoms": row.get::<String, _>("dust"),
            "min_withdrawal_atoms": row.get::<String, _>("min_withdrawal"),
            "gas_atoms": row.get::<String, _>("gas"),
            "hot_per_tx": row.get::<String, _>("hot_per_tx"),
            "hot_daily": row.get::<String, _>("hot_daily"),
            "warm_per_tx": row.get::<String, _>("warm_per_tx"),
            "warm_daily": row.get::<String, _>("warm_daily"),
            "account_per_tx": row.get::<String, _>("account_per_tx"),
            "account_daily": row.get::<String, _>("account_daily"),
            "announced_at": row.get::<DateTime<Utc>, _>("announced_at"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            "opening": row.get::<bool, _>("opening"),
            "created_by": row.get::<Uuid, _>("created_by"),
        })).collect::<Vec<_>>()
    })))
}

#[utoipa::path(get, path = "/ops/parameters/history", responses((status = 200, description = "Parameter history")), tag = "ops")]
pub async fn parameters_history(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    Ok(Json(
        super::desk::parameters_history(&state.db, &session).await?,
    ))
}

#[utoipa::path(get, path = "/ops/accounts/{id}", responses((status = 200, description = "Account")), tag = "ops")]
pub async fn account_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "kyc")
        && !has(&session, "compliance")
        && !has(&session, "withdrawals")
        && !has(&session, "market")
    {
        return Err(ExchangeError::RoleForbidden);
    }
    let account = state.db.get_account(id).await?;
    let mut body = serde_json::json!({
        "account_id": account.id,
        "status": account.status.as_str(),
    });
    if has(&session, "kyc") {
        let kind: Option<String> =
            sqlx::query_scalar("SELECT kind::text FROM parties WHERE account_id = $1")
                .bind(id)
                .fetch_optional(&state.db.postgres)
                .await?;
        let screening: Option<String> = sqlx::query_scalar(
            "SELECT sr.outcome::text FROM screening_results sr
             WHERE sr.application_id = (
                 SELECT id FROM kyc_applications
                 WHERE account_id = $1 ORDER BY submitted_at DESC LIMIT 1
             )
             ORDER BY sr.at DESC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&state.db.postgres)
        .await?;
        let history = sqlx::query(
            "SELECT status::text AS status, at FROM account_status_events WHERE account_id = $1 ORDER BY id DESC",
        )
        .bind(id)
        .fetch_all(&state.db.postgres)
        .await?;
        body["party_kind"] = serde_json::json!(kind);
        body["screening"] = serde_json::json!(screening);
        body["status_history"] = serde_json::json!(history
            .iter()
            .map(|row| serde_json::json!({
                "status": row.get::<String, _>("status"),
                "at": row.get::<DateTime<Utc>, _>("at"),
            }))
            .collect::<Vec<_>>());
    }
    if has(&session, "compliance") {
        body["close_only"] = serde_json::json!(account.close_only);
        let alerts = sqlx::query(
            "SELECT id, rule, created_at FROM surveillance_alerts
             WHERE venue_id = $1 AND detail->>'account_id' = $2
             ORDER BY created_at DESC LIMIT 50",
        )
        .bind(crate::venue::id())
        .bind(id.to_string())
        .fetch_all(&state.db.postgres)
        .await?;
        body["alerts"] = serde_json::json!(alerts
            .iter()
            .map(|row| serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "rule": row.get::<String, _>("rule"),
                "created_at": row.get::<DateTime<Utc>, _>("created_at"),
            }))
            .collect::<Vec<_>>());
        let limits = sqlx::query(
            "SELECT max_order_quote::text AS max_order_quote, max_open_orders, max_orders_per_minute,
                    max_daily_loss_quote::text AS max_daily_loss_quote, price_band_bps,
                    api_read_per_10s, api_trade_per_10s, effective_at
             FROM account_risk_limits WHERE account_id = $1 AND effective_at <= NOW()
             ORDER BY effective_at DESC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&state.db.postgres)
        .await?;
        body["risk_limits"] = match limits {
            None => serde_json::Value::Null,
            Some(row) => serde_json::json!({
                "max_order_quote": row.get::<Option<String>, _>("max_order_quote"),
                "max_open_orders": row.get::<Option<i32>, _>("max_open_orders"),
                "max_orders_per_minute": row.get::<Option<i32>, _>("max_orders_per_minute"),
                "max_daily_loss_quote": row.get::<Option<String>, _>("max_daily_loss_quote"),
                "price_band_bps": row.get::<Option<i32>, _>("price_band_bps"),
                "api_read_per_10s": row.get::<Option<i32>, _>("api_read_per_10s"),
                "api_trade_per_10s": row.get::<Option<i32>, _>("api_trade_per_10s"),
                "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            }),
        };
        let flagged: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM surveillance_alerts
                WHERE venue_id = $1 AND detail->>'account_id' = $2)",
        )
        .bind(crate::venue::id())
        .bind(id.to_string())
        .fetch_one(&state.db.postgres)
        .await?;
        body["pattern_flagged"] = serde_json::json!(flagged);
    }
    if has(&session, "market") && body.get("risk_limits").is_none() {
        let limits = sqlx::query(
            "SELECT max_order_quote::text AS max_order_quote, max_open_orders, max_orders_per_minute,
                    max_daily_loss_quote::text AS max_daily_loss_quote, price_band_bps,
                    api_read_per_10s, api_trade_per_10s, effective_at
             FROM account_risk_limits WHERE account_id = $1 AND effective_at <= NOW()
             ORDER BY effective_at DESC LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&state.db.postgres)
        .await?;
        body["risk_limits"] = match limits {
            None => serde_json::Value::Null,
            Some(row) => serde_json::json!({
                "max_order_quote": row.get::<Option<String>, _>("max_order_quote"),
                "max_open_orders": row.get::<Option<i32>, _>("max_open_orders"),
                "max_orders_per_minute": row.get::<Option<i32>, _>("max_orders_per_minute"),
                "max_daily_loss_quote": row.get::<Option<String>, _>("max_daily_loss_quote"),
                "price_band_bps": row.get::<Option<i32>, _>("price_band_bps"),
                "api_read_per_10s": row.get::<Option<i32>, _>("api_read_per_10s"),
                "api_trade_per_10s": row.get::<Option<i32>, _>("api_trade_per_10s"),
                "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            }),
        };
    }
    if has(&session, "withdrawals") {
        let rows = sqlx::query(
            "SELECT id, token_ticker, amount::text AS amount, status::text AS status, created_at
             FROM withdrawal_requests WHERE account_id = $1 ORDER BY created_at DESC LIMIT 20",
        )
        .bind(id)
        .fetch_all(&state.db.postgres)
        .await?;
        body["withdrawals"] = serde_json::json!(rows
            .iter()
            .map(|row| serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "token": row.get::<String, _>("token_ticker"),
                "amount": row.get::<String, _>("amount"),
                "status": row.get::<String, _>("status"),
                "created_at": row.get::<DateTime<Utc>, _>("created_at"),
            }))
            .collect::<Vec<_>>());
        let policies = sqlx::query(
            "SELECT DISTINCT ON (token_ticker) token_ticker, account_daily::text AS account_daily
             FROM asset_policies
             WHERE venue_id = $1 AND effective_at <= NOW()
             ORDER BY token_ticker, effective_at DESC",
        )
        .bind(crate::venue::id())
        .fetch_all(&state.db.postgres)
        .await?;
        let used = sqlx::query(
            "SELECT token_ticker, COALESCE(SUM(amount), 0)::text AS used
             FROM withdrawal_requests
             WHERE account_id = $1
               AND status::text NOT IN ('cancelled', 'rejected')
               AND (created_at AT TIME ZONE 'UTC')::date = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date
             GROUP BY token_ticker",
        )
        .bind(id)
        .fetch_all(&state.db.postgres)
        .await?;
        let used_map: std::collections::HashMap<String, String> = used
            .iter()
            .map(|row| {
                (
                    row.get::<String, _>("token_ticker"),
                    row.get::<String, _>("used"),
                )
            })
            .collect();
        body["daily_remaining"] = serde_json::json!(policies
            .iter()
            .map(|row| {
                let token = row.get::<String, _>("token_ticker");
                let cap = row.get::<String, _>("account_daily");
                let spent = used_map.get(&token).cloned().unwrap_or_else(|| "0".into());
                let remaining =
                    cap.parse::<i128>().unwrap_or(0) - spent.parse::<i128>().unwrap_or(0);
                serde_json::json!({
                    "token": token,
                    "account_daily": cap,
                    "used": spent,
                    "remaining": remaining.max(0).to_string(),
                })
            })
            .collect::<Vec<_>>());
    }
    Ok(Json(body))
}

#[utoipa::path(get, path = "/ops/staff/{id}/roles", responses((status = 200, description = "Role history")), tag = "ops")]
pub async fn staff_roles(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "legal").await?;
    let rows = sqlx::query(
        "SELECT role::text AS role, action, actor_a, actor_b, at
         FROM staff_role_events WHERE staff_id = $1 ORDER BY id DESC",
    )
    .bind(id)
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "events": rows.iter().map(|row| serde_json::json!({
            "role": row.get::<String, _>("role"),
            "action": row.get::<String, _>("action"),
            "actor_a": row.get::<Uuid, _>("actor_a"),
            "actor_b": row.get::<Option<Uuid>, _>("actor_b"),
            "at": row.get::<DateTime<Utc>, _>("at"),
        })).collect::<Vec<_>>()
    })))
}

#[utoipa::path(get, path = "/ops/house", responses((status = 200, description = "House book")), tag = "ops")]
pub async fn house_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "market") && !has(&session, "reconciliation") && !has(&session, "legal") {
        return Err(ExchangeError::RoleForbidden);
    }
    let enabled: bool = sqlx::query_scalar(
        "SELECT COALESCE(house_enabled, FALSE) FROM venue_controls WHERE venue_id = $1",
    )
    .bind(crate::venue::id())
    .fetch_one(&state.db.postgres)
    .await?;
    if !enabled {
        return Err(ExchangeError::NotFound);
    }
    let house_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM accounts WHERE venue_id = $1 AND kind = 'house'")
            .bind(crate::venue::id())
            .fetch_optional(&state.db.postgres)
            .await?;
    let limits = sqlx::query(
        "SELECT DISTINCT ON (token_ticker) token_ticker, orders_per_second, max_atoms::text AS max_atoms, effective_at
         FROM house_limits WHERE venue_id = $1 AND effective_at <= NOW()
         ORDER BY token_ticker, effective_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    let positions = if let Some(account_id) = house_id {
        sqlx::query(
            "SELECT token_ticker, available::text AS available, locked::text AS locked
             FROM balance_projections WHERE account_id = $1 ORDER BY token_ticker",
        )
        .bind(account_id)
        .fetch_all(&state.db.postgres)
        .await?
    } else {
        Vec::new()
    };
    let pool = sqlx::query(
        "SELECT token_ticker, owed_to_house::text AS owed FROM pool_positions WHERE venue_id = $1 ORDER BY token_ticker",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    let mut body = serde_json::json!({
        "house_account_id": house_id,
        "limits": limits.iter().map(|row| serde_json::json!({
            "token": row.get::<String, _>("token_ticker"),
            "orders_per_second": row.get::<i32, _>("orders_per_second"),
            "max_atoms": row.get::<String, _>("max_atoms"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        })).collect::<Vec<_>>(),
        "positions": positions.iter().map(|row| serde_json::json!({
            "token": row.get::<String, _>("token_ticker"),
            "available": row.get::<String, _>("available"),
            "locked": row.get::<String, _>("locked"),
        })).collect::<Vec<_>>(),
        "pool_owed": pool.iter().map(|row| serde_json::json!({
            "token": row.get::<String, _>("token_ticker"),
            "owed_to_house": row.get::<String, _>("owed"),
        })).collect::<Vec<_>>(),
    });
    if has(&session, "compliance") || has(&session, "market") {
        let alerts: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM surveillance_alerts a
             WHERE venue_id = $1 AND rule = 'house_dominance' AND NOT EXISTS (
                 SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id)",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body["house_dominance_open"] = serde_json::json!(alerts);
    }
    Ok(Json(body))
}

#[utoipa::path(get, path = "/ops/risk/today", responses((status = 200, description = "Risk strip")), tag = "ops")]
pub async fn risk_today(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let mut body = serde_json::Map::new();
    if has(&session, "market") || has(&session, "reconciliation") {
        let halted: bool =
            sqlx::query_scalar("SELECT trading_halted FROM venue_controls WHERE venue_id = $1")
                .bind(crate::venue::id())
                .fetch_one(&state.db.postgres)
                .await?;
        body.insert("trading_halted".into(), serde_json::json!(halted));
    }
    if has(&session, "market") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM markets WHERE venue_id = $1 AND status = 'halt'",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("markets_halted".into(), serde_json::json!(n));
    }
    if has(&session, "reconciliation") {
        let dirty: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM (
                    SELECT DISTINCT ON (token_ticker) clean
                    FROM reconciliations WHERE venue_id = $1
                    ORDER BY token_ticker, id DESC
                ) latest WHERE clean = FALSE)",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("reconciliation_dirty".into(), serde_json::json!(dirty));
    }
    if has(&session, "reconciliation") || has(&session, "withdrawals") {
        let halted: Vec<String> = sqlx::query_scalar(
            "SELECT token_ticker FROM asset_controls WHERE venue_id = $1 AND withdrawals_enabled = FALSE",
        )
        .bind(crate::venue::id())
        .fetch_all(&state.db.postgres)
        .await?;
        body.insert("withdrawals_halted".into(), serde_json::json!(halted));
    }
    if has(&session, "compliance") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM surveillance_alerts a
             WHERE venue_id = $1 AND created_at < NOW() - INTERVAL '4 hours'
               AND NOT EXISTS (SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id)",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("alerts_open_over_4h".into(), serde_json::json!(n));
    }
    if has(&session, "legal") || has(&session, "market") {
        let row = sqlx::query(
            "SELECT id, opened_at FROM incidents
             WHERE venue_id = $1 AND customer_impact = TRUE
               AND NOT EXISTS (
                   SELECT 1 FROM disclosures d
                   WHERE d.incident_id = incidents.id AND d.published_at IS NOT NULL)
             ORDER BY opened_at LIMIT 1",
        )
        .bind(crate::venue::id())
        .fetch_optional(&state.db.postgres)
        .await?;
        body.insert(
            "incident_unpublished".into(),
            match row {
                None => serde_json::Value::Null,
                Some(row) => serde_json::json!({
                    "id": row.get::<Uuid, _>("id"),
                    "opened_at": row.get::<DateTime<Utc>, _>("opened_at"),
                }),
            },
        );
    }
    if has(&session, "market") || has(&session, "compliance") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM surveillance_alerts a
             WHERE venue_id = $1 AND rule = 'house_dominance' AND NOT EXISTS (
                 SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id)",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("house_dominance_open".into(), serde_json::json!(n));
    }
    if has(&session, "market") || has(&session, "legal") {
        let blocked = if ops::filing_overdue(&state.db, Utc::now()).await? {
            Some("FILING_OVERDUE")
        } else if previous_asset_open(&state).await? {
            Some("PREVIOUS_ASSET_OPEN")
        } else {
            None
        };
        body.insert("go_live_blocked".into(), serde_json::json!(blocked));
    }
    Ok(Json(serde_json::Value::Object(body)))
}

async fn previous_asset_open(state: &AppState) -> Result<bool> {
    let previous: Option<(String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT m.base_ticker, g.created_at
         FROM go_live_events g
         JOIN markets m ON m.id = g.market_id
         WHERE g.venue_id = $1
         ORDER BY g.created_at DESC LIMIT 1",
    )
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?;
    let Some((token, event_at)) = previous else {
        return Ok(false);
    };
    let clean: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM reconciliations
            WHERE venue_id = $1 AND token_ticker = $2 AND clean AND at > $3
         )",
    )
    .bind(crate::venue::id())
    .bind(&token)
    .bind(event_at)
    .fetch_one(&state.db.postgres)
    .await?;
    Ok(!clean)
}

#[utoipa::path(
    get,
    path = "/ops/audit",
    params(ListQuery),
    responses((status = 200, description = "Audit")),
    tag = "ops"
)]
pub async fn audit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "engineering") && !has(&session, "legal") {
        return Err(ExchangeError::RoleForbidden);
    }
    let from = parse_time(query.from.as_deref())?;
    let to = parse_time(query.to.as_deref())?;
    let limit = page_limit(query.limit);
    let rows = sqlx::query(
        "SELECT id, action, at, actor_staff_id FROM audit_log
         WHERE ($1::text IS NULL OR action = $1)
           AND ($2::timestamptz IS NULL OR at >= $2)
           AND ($3::timestamptz IS NULL OR at <= $3)
           AND ($4::bigint IS NULL OR id < $4)
         ORDER BY id DESC LIMIT $5",
    )
    .bind(query.action.as_deref())
    .bind(from)
    .bind(to)
    .bind(
        query
            .cursor
            .as_ref()
            .and_then(|value| value.parse::<i64>().ok()),
    )
    .bind(limit)
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "events": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<i64, _>("id"),
            "action": row.get::<String, _>("action"),
            "at": row.get::<DateTime<Utc>, _>("at"),
            "actor_staff_id": row.get::<Option<Uuid>, _>("actor_staff_id"),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StaffDisableRequest {
    pub staff_id: Uuid,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/staff/disable", request_body = StaffDisableRequest, responses((status = 200, description = "Staff disabled")), tag = "ops")]
pub async fn staff_disable(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<StaffDisableRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "staff_id": request.staff_id, "reason": request.reason });
    ops::dual::run(
        &db,
        &session,
        "staff_disable",
        &request.staff_id.to_string(),
        "legal",
        "legal",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query("SELECT staff_disable($1, $2, $3, $4)")
                .bind(request.staff_id)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .execute(&db.postgres)
                .await
                .map_err(raised)?;
            Ok(())
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StaffSubjectRequest {
    pub staff_id: Uuid,
    pub account_id: Uuid,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/staff/subject", request_body = StaffSubjectRequest, responses((status = 200, description = "Subject linked")), tag = "ops")]
pub async fn staff_subject(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<StaffSubjectRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "staff_id": request.staff_id,
        "account_id": request.account_id,
        "reason": request.reason,
    });
    ops::dual::run(
        &db,
        &session,
        "staff_subject",
        &format!("{}:{}", request.staff_id, request.account_id),
        "legal",
        "legal",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query("SELECT staff_set_subject_ops($1, $2, $3, $4, $5)")
                .bind(request.staff_id)
                .bind(request.account_id)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .execute(&db.postgres)
                .await
                .map_err(raised)?;
            Ok(())
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SurveillanceParamRequest {
    pub enabled: bool,
    pub wash_window_seconds: i32,
    pub cancel_window_seconds: i32,
    pub cancel_min_count: i32,
    pub cancel_ratio_bps: i32,
    pub cancel_move_bps: i32,
    pub push_window_seconds: i32,
    pub push_min_prints: i32,
    pub push_max_print_quote: String,
    pub push_band_bps: i32,
    pub risky_window_seconds: i32,
    pub shared_window_seconds: i32,
    pub shared_min_accounts: i32,
    pub pass_window_seconds: i32,
    pub pass_near_bps: i32,
    pub scan_interval_seconds: i32,
    pub house_share_bps: i32,
    pub house_window_seconds: i32,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/surveillance", request_body = SurveillanceParamRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_surveillance(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SurveillanceParamRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "compliance").await?;
    let db = state.db.clone();
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "enabled": request.enabled,
        "wash_window_seconds": request.wash_window_seconds,
        "cancel_window_seconds": request.cancel_window_seconds,
        "cancel_min_count": request.cancel_min_count,
        "cancel_ratio_bps": request.cancel_ratio_bps,
        "cancel_move_bps": request.cancel_move_bps,
        "push_window_seconds": request.push_window_seconds,
        "push_min_prints": request.push_min_prints,
        "push_max_print_quote": request.push_max_print_quote,
        "push_band_bps": request.push_band_bps,
        "risky_window_seconds": request.risky_window_seconds,
        "shared_window_seconds": request.shared_window_seconds,
        "shared_min_accounts": request.shared_min_accounts,
        "pass_window_seconds": request.pass_window_seconds,
        "pass_near_bps": request.pass_near_bps,
        "scan_interval_seconds": request.scan_interval_seconds,
        "house_share_bps": request.house_share_bps,
        "house_window_seconds": request.house_window_seconds,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "param_surveillance",
        "venue",
        "compliance",
        "compliance",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT surveillance_parameters_insert($1,$2,$3,$4,$5,$6,$7,$8,$9,$10::numeric,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23)",
            )
            .bind(crate::venue::id())
            .bind(request.enabled)
            .bind(request.wash_window_seconds)
            .bind(request.cancel_window_seconds)
            .bind(request.cancel_min_count)
            .bind(request.cancel_ratio_bps)
            .bind(request.cancel_move_bps)
            .bind(request.push_window_seconds)
            .bind(request.push_min_prints)
            .bind(&request.push_max_print_quote)
            .bind(request.push_band_bps)
            .bind(request.risky_window_seconds)
            .bind(request.shared_window_seconds)
            .bind(request.shared_min_accounts)
            .bind(request.pass_window_seconds)
            .bind(request.pass_near_bps)
            .bind(request.scan_interval_seconds)
            .bind(request.house_share_bps)
            .bind(request.house_window_seconds)
            .bind(effective)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&request.reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ComplaintParamRequest {
    pub deadline_days: i32,
    pub effective_at: Option<String>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/complaints", request_body = ComplaintParamRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_complaints(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ComplaintParamRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let id: Uuid = sqlx::query_scalar("SELECT complaint_parameters_insert($1, $2, $3, $4, $5)")
        .bind(crate::venue::id())
        .bind(request.deadline_days)
        .bind(parse_time(request.effective_at.as_deref())?)
        .bind(session.staff_id)
        .bind(&request.reason)
        .fetch_one(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TaxParamRequest {
    pub withholding_bps: i32,
    pub rounding: String,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/tax", request_body = TaxParamRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_tax(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<TaxParamRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "withholding_bps": request.withholding_bps,
        "rounding": request.rounding,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "param_tax",
        "venue",
        "legal",
        "legal",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT tax_parameters_insert($1, $2, $3, $4, $5, $6, $7)")
                .bind(crate::venue::id())
                .bind(request.withholding_bps)
                .bind(&request.rounding)
                .bind(effective)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ComplianceParamRequest {
    pub travel_rule_usd_cents: i32,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/compliance", request_body = ComplianceParamRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_compliance(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ComplianceParamRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "compliance").await?;
    let db = state.db.clone();
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "travel_rule_usd_cents": request.travel_rule_usd_cents,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "param_compliance",
        "venue",
        "compliance",
        "compliance",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT compliance_parameters_insert($1, $2, $3, $4, $5, $6)")
                .bind(crate::venue::id())
                .bind(request.travel_rule_usd_cents)
                .bind(effective)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct FxRateRequest {
    pub vnd_per_usd_numerator: String,
    pub vnd_per_usd_denominator: String,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

fn positive_integer(value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ExchangeError::InvalidParameter {
            message: "numerator and denominator must be positive integers".into(),
        });
    }
    let parsed: u128 = trimmed
        .parse()
        .map_err(|_| ExchangeError::InvalidParameter {
            message: "numerator and denominator must be positive integers".into(),
        })?;
    if parsed == 0 {
        return Err(ExchangeError::InvalidParameter {
            message: "numerator and denominator must be positive integers".into(),
        });
    }
    Ok(parsed.to_string())
}

#[utoipa::path(post, path = "/ops/parameters/fx-rate", request_body = FxRateRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_fx_rate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<FxRateRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    let numerator = positive_integer(&request.vnd_per_usd_numerator)?;
    let denominator = positive_integer(&request.vnd_per_usd_denominator)?;
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "vnd_per_usd_numerator": numerator,
        "vnd_per_usd_denominator": denominator,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "param_fx_rate",
        "venue",
        "legal",
        "legal",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT fx_rates_insert($1, $2::numeric, $3::numeric, $4, $5, $6, $7)",
            )
            .bind(crate::venue::id())
            .bind(&numerator)
            .bind(&denominator)
            .bind(effective)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&request.reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PriceMarkRequest {
    pub token: String,
    pub vnd_numerator: String,
    pub vnd_denominator: String,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/price-mark", request_body = PriceMarkRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_price_mark(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<PriceMarkRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    let token = request.token.trim().to_uppercase();
    if token.is_empty() {
        return Err(ExchangeError::InvalidParameter {
            message: "token is required".into(),
        });
    }
    let numerator = positive_integer(&request.vnd_numerator)?;
    let denominator = positive_integer(&request.vnd_denominator)?;
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "token": token,
        "vnd_numerator": numerator,
        "vnd_denominator": denominator,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let insert_token = token.clone();
    let insert_numerator = numerator.clone();
    let insert_denominator = denominator.clone();
    let insert_reason = request.reason.clone();
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "param_price_mark",
        &token,
        "legal",
        "legal",
        &payload,
        request.reason.trim().to_string(),
        move |pair, db| async move {
            sqlx::query_scalar(
                "SELECT price_marks_insert($1, $2, $3::numeric, $4::numeric, $5, $6, $7, $8)",
            )
            .bind(crate::venue::id())
            .bind(&insert_token)
            .bind(&insert_numerator)
            .bind(&insert_denominator)
            .bind(effective)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&insert_reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RiskCapRequest {
    pub max_order_quote: String,
    pub max_open_orders: i32,
    pub max_orders_per_minute: i32,
    pub max_daily_loss_quote: String,
    pub price_band_bps: i32,
    pub api_read_per_10s: i32,
    pub api_trade_per_10s: i32,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/risk-caps", request_body = RiskCapRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_risk_caps(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RiskCapRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let db = state.db.clone();
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "max_order_quote": request.max_order_quote,
        "max_open_orders": request.max_open_orders,
        "max_orders_per_minute": request.max_orders_per_minute,
        "max_daily_loss_quote": request.max_daily_loss_quote,
        "price_band_bps": request.price_band_bps,
        "api_read_per_10s": request.api_read_per_10s,
        "api_trade_per_10s": request.api_trade_per_10s,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "param_risk_caps",
        "venue",
        "market",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT venue_risk_caps_insert($1, $2::numeric, $3, $4, $5::numeric, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(crate::venue::id())
            .bind(&request.max_order_quote)
            .bind(request.max_open_orders)
            .bind(request.max_orders_per_minute)
            .bind(&request.max_daily_loss_quote)
            .bind(request.price_band_bps)
            .bind(request.api_read_per_10s)
            .bind(request.api_trade_per_10s)
            .bind(effective)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&request.reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CircuitParamRequest {
    pub market_id: String,
    pub band_bps: i32,
    pub window_seconds: i32,
    pub effective_at: Option<String>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/circuit", request_body = CircuitParamRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_circuit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CircuitParamRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let id: Uuid = sqlx::query_scalar("SELECT circuit_breakers_insert($1, $2, $3, $4, $5, $6)")
        .bind(&request.market_id)
        .bind(request.band_bps)
        .bind(request.window_seconds)
        .bind(parse_time(request.effective_at.as_deref())?)
        .bind(session.staff_id)
        .bind(&request.reason)
        .fetch_one(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MarketRiskRequest {
    pub market_id: String,
    pub max_slippage_bps: i32,
    pub effective_at: Option<String>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/market-risk", request_body = MarketRiskRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_market_risk(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MarketRiskRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    ops_reason_ok(&request.reason)?;
    let effective = reject_past(parse_time(request.effective_at.as_deref())?)?;
    let id: Uuid = sqlx::query_scalar("SELECT market_risk_insert($1, $2, $3, $4)")
        .bind(&request.market_id)
        .bind(request.max_slippage_bps)
        .bind(effective)
        .bind(session.staff_id)
        .fetch_one(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct HouseLimitRequest {
    pub token: String,
    pub orders_per_second: i32,
    pub max_atoms: String,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/house-limits", request_body = HouseLimitRequest, responses((status = 200, description = "Row inserted")), tag = "ops")]
pub async fn insert_house_limits(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<HouseLimitRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    ops_reason_ok(&request.reason)?;
    let effective = reject_past(parse_time(request.effective_at.as_deref())?)?;
    let payload = serde_json::json!({
        "token": request.token,
        "orders_per_second": request.orders_per_second,
        "max_atoms": request.max_atoms,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "param_house_limits",
        &request.token.clone(),
        "market",
        "reconciliation",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT house_limits_insert($1, $2, $3, $4::numeric, $5, $6, $7)")
                .bind(crate::venue::id())
                .bind(&request.token)
                .bind(request.orders_per_second)
                .bind(&request.max_atoms)
                .bind(effective)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UserBotsRequest {
    pub enabled: bool,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/parameters/user-bots", request_body = UserBotsRequest, responses((status = 200, description = "Flag stored")), tag = "ops")]
pub async fn insert_user_bots(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<UserBotsRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "enabled": request.enabled, "reason": request.reason });
    ops::dual::run(
        &db,
        &session,
        "param_user_bots",
        "venue",
        "market",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            ops::set_user_bots_enabled(
                &db,
                pair.actor_a,
                pair.actor_b,
                request.enabled,
                &request.reason.clone(),
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AssetPolicyRequest {
    pub token: String,
    pub confirmations_credit: i32,
    pub confirmations_final: i32,
    pub dust_atoms: String,
    pub min_withdrawal_atoms: String,
    pub gas_atoms: String,
    pub hot_per_tx: String,
    pub hot_daily: String,
    pub warm_per_tx: String,
    pub warm_daily: String,
    pub account_per_tx: String,
    pub account_daily: String,
    pub recon_tolerance_atoms: Option<String>,
    pub recon_max_age_seconds: Option<i32>,
    pub requires_memo: Option<bool>,
    pub address_pattern: String,
    pub min_sources: Option<i32>,
    /// `sim`, `bitcoin`, `evm` or `other`. Omitted keeps the token's latest declaration.
    pub network: Option<String>,
    /// For example `bitcoin-regtest` or `eip155:31337`.
    pub network_id: Option<String>,
    /// Contract address of an EVM token. Empty for the native coin.
    pub contract: Option<String>,
    pub announced_at: Option<String>,
    pub effective_at: Option<String>,
    pub opening: Option<bool>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/assets/policies", request_body = AssetPolicyRequest, responses((status = 200, description = "Policy inserted")), tag = "ops")]
pub async fn insert_asset_policy(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AssetPolicyRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let declaration = crate::custody::adapter::declare(
        &db,
        &request.token.clone(),
        request.network.as_deref(),
        request.network_id.as_deref(),
        request.contract.as_deref(),
        &request.address_pattern.clone(),
    )
    .await?;
    // Settings of a real chain that a form leaves out stay as they are.
    let kept = if declaration.family.is_real() {
        crate::custody::policy::effective_policy(
            &db.postgres,
            crate::venue::id(),
            &request.token.clone(),
        )
        .await?
    } else {
        None
    };
    let announced = parse_time(request.announced_at.as_deref())?;
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "token": request.token,
        "confirmations_credit": request.confirmations_credit,
        "confirmations_final": request.confirmations_final,
        "dust_atoms": request.dust_atoms,
        "min_withdrawal_atoms": request.min_withdrawal_atoms,
        "gas_atoms": request.gas_atoms,
        "hot_per_tx": request.hot_per_tx,
        "hot_daily": request.hot_daily,
        "warm_per_tx": request.warm_per_tx,
        "warm_daily": request.warm_daily,
        "account_per_tx": request.account_per_tx,
        "account_daily": request.account_daily,
        "recon_tolerance_atoms": request.recon_tolerance_atoms,
        "recon_max_age_seconds": request.recon_max_age_seconds,
        "requires_memo": request.requires_memo,
        "address_pattern": request.address_pattern,
        "min_sources": request.min_sources,
        "announced_at": request.announced_at,
        "effective_at": request.effective_at,
        "opening": request.opening,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "asset_policy",
        &request.token.clone(),
        "market",
        "reconciliation",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT asset_policy_insert_pair($1,$2,$3,$4,$5::numeric,$6::numeric,$7::numeric,$8::numeric,$9::numeric,$10::numeric,$11::numeric,$12::numeric,$13::numeric,$14::numeric,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27)",
            )
            .bind(crate::venue::id())
            .bind(&request.token)
            .bind(request.confirmations_credit)
            .bind(request.confirmations_final)
            .bind(&request.dust_atoms)
            .bind(&request.min_withdrawal_atoms)
            .bind(&request.gas_atoms)
            .bind(&request.hot_per_tx)
            .bind(&request.hot_daily)
            .bind(&request.warm_per_tx)
            .bind(&request.warm_daily)
            .bind(&request.account_per_tx)
            .bind(&request.account_daily)
            .bind(
                request
                    .recon_tolerance_atoms
                    .clone()
                    .or_else(|| kept.as_ref().map(|p| p.recon_tolerance_atoms.to_string()))
                    .unwrap_or_else(|| "0".to_string()),
            )
            .bind(
                request
                    .recon_max_age_seconds
                    .or_else(|| kept.as_ref().map(|p| p.recon_max_age_seconds as i32))
                    .unwrap_or(3600),
            )
            .bind(
                request
                    .requires_memo
                    .or_else(|| kept.as_ref().map(|p| p.requires_memo))
                    .unwrap_or(false),
            )
            .bind(&request.address_pattern)
            .bind(
                request
                    .min_sources
                    .or_else(|| kept.as_ref().map(|p| p.min_sources as i32))
                    .unwrap_or(2),
            )
            .bind(announced)
            .bind(effective)
            .bind(request.opening.unwrap_or(false))
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&request.reason)
            .bind(declaration.family.as_str())
            .bind(&declaration.network_id)
            .bind(declaration.contract.as_deref())
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AssetCreateRequest {
    pub ticker: String,
    pub decimals: i32,
    pub name: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/assets", request_body = AssetCreateRequest, responses((status = 200, description = "Token created")), tag = "ops")]
pub async fn create_asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AssetCreateRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "ticker": request.ticker,
        "decimals": request.decimals,
        "name": request.name,
        "reason": request.reason,
    });
    let ticker: String = ops::dual::run(
        &db,
        &session,
        "asset_create",
        &request.ticker.clone(),
        "legal",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT token_create_ops($1, $2, $3, $4, $5, $6, $7)")
                .bind(crate::venue::id())
                .bind(&request.ticker)
                .bind(request.decimals)
                .bind(&request.name)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ticker": ticker })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MarketCreateRequest {
    pub base: String,
    pub quote: Option<String>,
    pub tick_size: String,
    pub lot_size: String,
    pub min_size: String,
    pub investor_scope: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/markets", request_body = MarketCreateRequest, responses((status = 200, description = "Market created")), tag = "ops")]
pub async fn create_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MarketCreateRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "base": request.base,
        "quote": request.quote,
        "tick_size": request.tick_size,
        "lot_size": request.lot_size,
        "min_size": request.min_size,
        "investor_scope": request.investor_scope,
        "reason": request.reason,
    });
    let id: String = ops::dual::run(
        &db,
        &session,
        "market_create",
        &request.base.clone(),
        "legal",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT market_create_ops($1, $2, $3, $4::numeric, $5::numeric, $6::numeric, $7, $8, $9, $10)",
            )
            .bind(crate::venue::id())
            .bind(&request.base)
            .bind(request.quote.as_deref())
            .bind(&request.tick_size)
            .bind(&request.lot_size)
            .bind(&request.min_size)
            .bind(request.investor_scope.as_deref())
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&request.reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

/// Whether a token can still be edited or removed, and the draft markets that follow it.
#[utoipa::path(get, path = "/ops/assets/{ticker}/draft", responses((status = 200, description = "Draft state of a token")), tag = "ops")]
pub async fn asset_draft(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ticker): Path<String>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "legal").await?;
    let mut blocker: Option<String> = sqlx::query_scalar("SELECT token_draft_blocker($1)")
        .bind(&ticker)
        .fetch_one(&state.db.postgres)
        .await?;
    if blocker.as_deref() == Some("missing") {
        return Err(ExchangeError::NotFound);
    }
    let markets: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, venue_id FROM markets WHERE base_ticker = $1 OR quote_ticker = $1 ORDER BY id",
    )
    .bind(&ticker)
    .fetch_all(&state.db.postgres)
    .await?;
    if blocker.is_none() && markets.iter().any(|(_, venue)| venue != crate::venue::id()) {
        blocker = Some("markets".into());
    }
    Ok(Json(serde_json::json!({
        "ticker": ticker,
        "blocker": blocker,
        "markets": markets.into_iter()
            .filter(|(_, venue)| venue == crate::venue::id())
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AssetEditRequest {
    pub ticker: String,
    pub new_ticker: String,
    pub decimals: i32,
    pub name: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/assets/edit", request_body = AssetEditRequest, responses((status = 200, description = "Draft token edited")), tag = "ops")]
pub async fn edit_asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AssetEditRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "ticker": request.ticker,
        "new_ticker": request.new_ticker,
        "decimals": request.decimals,
        "name": request.name,
        "reason": request.reason,
    });
    let ticker: String = ops::dual::run(
        &db,
        &session,
        "asset_edit",
        &request.ticker.clone(),
        "legal",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT token_edit_ops($1, $2, $3, $4, $5, $6, $7, $8)")
                .bind(crate::venue::id())
                .bind(&request.ticker)
                .bind(&request.new_ticker)
                .bind(request.decimals)
                .bind(&request.name)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ticker": ticker })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AssetRemoveRequest {
    pub ticker: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/assets/remove", request_body = AssetRemoveRequest, responses((status = 200, description = "Draft token removed with its draft markets")), tag = "ops")]
pub async fn remove_asset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AssetRemoveRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "ticker": request.ticker, "reason": request.reason });
    let ticker: String = ops::dual::run(
        &db,
        &session,
        "asset_remove",
        &request.ticker.clone(),
        "legal",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT token_remove_ops($1, $2, $3, $4, $5)")
                .bind(crate::venue::id())
                .bind(&request.ticker)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ticker": ticker })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MarketEditRequest {
    pub market_id: String,
    pub base: String,
    pub tick_size: String,
    pub lot_size: String,
    pub min_size: String,
    pub investor_scope: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

fn positive_atoms(value: &str) -> Result<String> {
    match value.trim().parse::<u128>() {
        Ok(atoms) if atoms > 0 => Ok(atoms.to_string()),
        _ => Err(ExchangeError::InvalidParameter {
            message: "tick, lot and min size must be positive integers".into(),
        }),
    }
}

#[utoipa::path(post, path = "/ops/markets/edit", request_body = MarketEditRequest, responses((status = 200, description = "Draft market edited")), tag = "ops")]
pub async fn edit_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MarketEditRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let tick = positive_atoms(&request.tick_size)?;
    let lot = positive_atoms(&request.lot_size)?;
    let min = positive_atoms(&request.min_size)?;
    let payload = serde_json::json!({
        "market_id": request.market_id,
        "base": request.base,
        "tick_size": tick,
        "lot_size": lot,
        "min_size": min,
        "investor_scope": request.investor_scope,
        "reason": request.reason,
    });
    let id: String = ops::dual::run(
        &db,
        &session,
        "market_edit",
        &request.market_id.clone(),
        "legal",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT market_edit_ops($1, $2, $3, $4::numeric, $5::numeric, $6::numeric, $7, $8, $9, $10)",
            )
            .bind(crate::venue::id())
            .bind(&request.market_id)
            .bind(&request.base)
            .bind(&tick)
            .bind(&lot)
            .bind(&min)
            .bind(&request.investor_scope)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&request.reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MarketRemoveRequest {
    pub market_id: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/markets/remove", request_body = MarketRemoveRequest, responses((status = 200, description = "Draft market removed")), tag = "ops")]
pub async fn remove_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MarketRemoveRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "market_id": request.market_id, "reason": request.reason });
    let id: String = ops::dual::run(
        &db,
        &session,
        "market_remove",
        &request.market_id.clone(),
        "legal",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT market_remove_ops($1, $2, $3, $4, $5)")
                .bind(crate::venue::id())
                .bind(&request.market_id)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MarketParamsRequest {
    pub market_id: String,
    pub tick_size: String,
    pub lot_size: String,
    pub min_size: String,
    pub effective_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/markets/params", request_body = MarketParamsRequest, responses((status = 200, description = "Params inserted")), tag = "ops")]
pub async fn insert_market_params(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MarketParamsRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let db = state.db.clone();
    let effective = parse_time(request.effective_at.as_deref())?;
    let payload = serde_json::json!({
        "market_id": request.market_id,
        "tick_size": request.tick_size,
        "lot_size": request.lot_size,
        "min_size": request.min_size,
        "effective_at": request.effective_at,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "market_params",
        &request.market_id.clone(),
        "market",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT market_params_insert($1, $2::numeric, $3::numeric, $4::numeric, $5, $6, $7, $8)",
            )
            .bind(&request.market_id)
            .bind(&request.tick_size)
            .bind(&request.lot_size)
            .bind(&request.min_size)
            .bind(effective)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(&request.reason)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AccountRiskRequest {
    pub account_id: Uuid,
    pub max_order_quote: Option<String>,
    pub max_open_orders: Option<i32>,
    pub max_orders_per_minute: Option<i32>,
    pub max_daily_loss_quote: Option<String>,
    pub price_band_bps: Option<i32>,
    pub api_read_per_10s: Option<i32>,
    pub api_trade_per_10s: Option<i32>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/accounts/risk-limits", request_body = AccountRiskRequest, responses((status = 200, description = "Limits inserted")), tag = "ops")]
pub async fn insert_account_risk(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AccountRiskRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    if !has(&session, "compliance") && !has(&session, "market") {
        return Err(ExchangeError::RoleForbidden);
    }
    let payload = serde_json::json!({
        "account_id": request.account_id,
        "max_order_quote": request.max_order_quote,
        "max_open_orders": request.max_open_orders,
        "max_orders_per_minute": request.max_orders_per_minute,
        "max_daily_loss_quote": request.max_daily_loss_quote,
        "price_band_bps": request.price_band_bps,
        "api_read_per_10s": request.api_read_per_10s,
        "api_trade_per_10s": request.api_trade_per_10s,
        "reason": request.reason,
    });
    let target = request.account_id.to_string();
    let role = if has(&session, "compliance") {
        "compliance"
    } else {
        "market"
    };
    if ops::dual::pending(&db, "account_risk", &target)
        .await?
        .is_some()
    {
        let id: Uuid = ops::dual::run(
            &db,
            &session,
            "account_risk",
            &target,
            role,
            role,
            &payload,
            request.reason.trim().to_string(),
            |pair, db| async move {
                sqlx::query_scalar(
                    "SELECT account_risk_limits_insert($1, $2::numeric, $3, $4, $5::numeric, $6, $7, $8, $9, $10, $11)",
                )
                .bind(request.account_id)
                .bind(request.max_order_quote.as_deref())
                .bind(request.max_open_orders)
                .bind(request.max_orders_per_minute)
                .bind(request.max_daily_loss_quote.as_deref())
                .bind(request.price_band_bps)
                .bind(request.api_read_per_10s)
                .bind(request.api_trade_per_10s)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
            },
        )
        .await?;
        return Ok(Json(serde_json::json!({ "id": id })));
    }
    match sqlx::query_scalar::<_, Uuid>(
        "SELECT account_risk_limits_insert($1, $2::numeric, $3, $4, $5::numeric, $6, $7, $8, $9, $10, $11)",
    )
    .bind(request.account_id)
    .bind(request.max_order_quote.as_deref())
    .bind(request.max_open_orders)
    .bind(request.max_orders_per_minute)
    .bind(request.max_daily_loss_quote.as_deref())
    .bind(request.price_band_bps)
    .bind(request.api_read_per_10s)
    .bind(request.api_trade_per_10s)
    .bind(session.staff_id)
    .bind(None::<Uuid>)
    .bind(&request.reason)
    .fetch_one(&db.postgres)
    .await
    {
        Ok(id) => Ok(Json(serde_json::json!({ "id": id }))),
        Err(error) => {
            let mapped = raised(error);
            if matches!(mapped, ExchangeError::ApprovalNeedsSecond) {
                ops::dual::seat(
                    &db,
                    &session,
                    "account_risk",
                    &target,
                    role,
                    role,
                    &payload,
                    request.reason.trim().to_string(),
                )
                .await?;
            }
            Err(mapped)
        }
    }
}

#[utoipa::path(get, path = "/ops/venue/banks", responses((status = 200, description = "Venue bank accounts")), tag = "ops")]
pub async fn list_venue_banks(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "market") && !has(&session, "reconciliation") && !has(&session, "legal") {
        return Err(ExchangeError::RoleForbidden);
    }
    if !crate::venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    let keys = crate::kyc::keys()?;
    let declared = crate::fiat::venue_bank_last4(&state.db, &keys).await?;
    let last4: std::collections::HashMap<_, _> = declared.into_iter().collect();
    let controls =
        crate::custody::policy::controls(&state.db.postgres, crate::venue::id(), "VND").await?;
    Ok(Json(serde_json::json!({
        "accounts": crate::fiat::VENUE_BANK_PURPOSES.iter().map(|purpose| {
            serde_json::json!({
                "purpose": purpose,
                "last4": last4.get(*purpose),
                "declared": last4.contains_key(*purpose),
            })
        }).collect::<Vec<_>>(),
        "credits_enabled": controls.as_ref().map(|row| row.credits_enabled),
        "withdrawals_enabled": controls.as_ref().map(|row| row.withdrawals_enabled),
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VenueBankRequest {
    pub purpose: String,
    pub account_number: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/venue/banks", request_body = VenueBankRequest, responses((status = 200, description = "Venue bank account declared")), tag = "ops")]
pub async fn insert_venue_bank(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<VenueBankRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    if !crate::venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    if let Err(message) = crate::kyc::validate_reason(request.reason.trim()) {
        return Err(ExchangeError::InvalidParameter { message });
    }
    let keys = crate::kyc::keys()?;
    let payload = serde_json::json!({
        "purpose": request.purpose,
        "account_number": request.account_number,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "venue_bank",
        &request.purpose.trim().to_string(),
        "legal",
        "legal",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            crate::fiat::insert_venue_bank_account_ops(
                &db,
                &keys,
                request.purpose.trim(),
                &request.account_number.clone(),
                pair.actor_a,
                pair.actor_b,
                request.reason.trim(),
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VenueFiatEnableRequest {
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/venue/fiat", request_body = VenueFiatEnableRequest, responses((status = 200, description = "VND gateway enabled")), tag = "ops")]
pub async fn enable_venue_fiat(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<VenueFiatEnableRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    if !crate::venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    if let Err(message) = crate::kyc::validate_reason(request.reason.trim()) {
        return Err(ExchangeError::InvalidParameter { message });
    }
    sqlx::query("SELECT venue_fiat_enable_ops($1, $2, $3)")
        .bind(crate::venue::id())
        .bind(session.staff_id)
        .bind(request.reason.trim())
        .execute(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "enabled": true })))
}

#[utoipa::path(get, path = "/ops/venue/fiat-feed", responses((status = 200, description = "Current VND statement source")), tag = "ops")]
pub async fn get_venue_fiat_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "market") && !has(&session, "reconciliation") && !has(&session, "legal") {
        return Err(ExchangeError::RoleForbidden);
    }
    if !crate::venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    let row = sqlx::query(
        "SELECT kind, base_url, file_inbox, file_outbox, file_done, participant_id,
                credential_ciphertext IS NOT NULL AS credential_set, created_at
         FROM fiat_feed_configs WHERE venue_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?;
    Ok(Json(match row {
        Some(row) => serde_json::json!({
            "kind": row.get::<String, _>("kind"),
            "base_url": row.get::<Option<String>, _>("base_url"),
            "file_inbox": row.get::<Option<String>, _>("file_inbox"),
            "file_outbox": row.get::<Option<String>, _>("file_outbox"),
            "file_done": row.get::<Option<String>, _>("file_done"),
            "participant_id": row.get::<Option<String>, _>("participant_id"),
            "credential_set": row.get::<bool, _>("credential_set"),
            "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        }),
        None => serde_json::json!({ "kind": null }),
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct VenueFiatFeedRequest {
    pub kind: String,
    pub base_url: Option<String>,
    pub file_inbox: Option<String>,
    pub file_outbox: Option<String>,
    pub file_done: Option<String>,
    pub participant_id: Option<String>,
    pub credential: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/venue/fiat-feed", request_body = VenueFiatFeedRequest, responses((status = 200, description = "VND statement source recorded")), tag = "ops")]
pub async fn insert_venue_fiat_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<VenueFiatFeedRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    let db = state.db.clone();
    if !crate::venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    if let Err(message) = crate::kyc::validate_reason(request.reason.trim()) {
        return Err(ExchangeError::InvalidParameter { message });
    }
    let keys = crate::kyc::keys()?;
    let credential = request.credential.as_deref().map(str::trim).unwrap_or("");
    let sealed = if !credential.is_empty() {
        Some(keys.seal(credential.as_bytes())?)
    } else {
        sqlx::query_scalar::<_, Option<Vec<u8>>>(
            "SELECT credential_ciphertext FROM fiat_feed_configs
             WHERE venue_id = $1 ORDER BY created_at DESC LIMIT 1",
        )
        .bind(crate::venue::id())
        .fetch_optional(&db.postgres)
        .await?
        .flatten()
    };
    let payload = serde_json::json!({
        "kind": request.kind,
        "base_url": request.base_url,
        "file_inbox": request.file_inbox,
        "file_outbox": request.file_outbox,
        "file_done": request.file_done,
        "participant_id": request.participant_id,
        "credential_set": !credential.is_empty(),
        "credential_sealed": sealed.as_ref().map(hex::encode),
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "fiat_feed",
        "venue",
        "reconciliation",
        "reconciliation",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            let sealed = pair
                .payload
                .get("credential_sealed")
                .and_then(|value| value.as_str())
                .and_then(|value| hex::decode(value).ok())
                .or(sealed);
            sqlx::query_scalar(
                "SELECT fiat_feed_insert_ops($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(crate::venue::id())
            .bind(request.kind.trim())
            .bind(request.base_url.as_deref())
            .bind(request.file_inbox.as_deref())
            .bind(request.file_outbox.as_deref())
            .bind(request.file_done.as_deref())
            .bind(request.participant_id.as_deref())
            .bind(sealed)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(request.reason.trim())
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

fn chain_token(token: &str) -> Result<&str> {
    let token = token.trim();
    if token.is_empty() || token == "VND" {
        return Err(ExchangeError::InvalidParameter {
            message: "chain custody is not used for this asset".into(),
        });
    }
    Ok(token)
}

#[utoipa::path(get, path = "/ops/assets/{ticker}/custody", responses((status = 200, description = "Chain custody setup")), tag = "ops")]
pub async fn asset_custody(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(ticker): Path<String>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !has(&session, "market") && !has(&session, "reconciliation") && !has(&session, "legal") {
        return Err(ExchangeError::RoleForbidden);
    }
    let token = chain_token(&ticker)?;
    let venue = crate::venue::id();
    let policy = crate::custody::policy::effective_policy(&state.db.postgres, venue, token).await?;
    let controls = crate::custody::policy::controls(&state.db.postgres, venue, token).await?;
    let sources = sqlx::query(
        "SELECT id, name, rpc_url FROM chain_sources WHERE venue_id = $1 AND token_ticker = $2 ORDER BY name",
    )
    .bind(venue)
    .bind(token)
    .fetch_all(&state.db.postgres)
    .await?;
    let addresses = sqlx::query(
        "SELECT id, tier::TEXT AS tier, address, active
         FROM custody_addresses
         WHERE venue_id = $1 AND token_ticker = $2 AND account_id IS NULL
         ORDER BY tier, created_at",
    )
    .bind(venue)
    .bind(token)
    .fetch_all(&state.db.postgres)
    .await?;
    let halted: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM halt_events WHERE venue_id = $1 AND token_ticker = $2
         ) AND EXISTS (
            SELECT 1 FROM asset_controls
            WHERE venue_id = $1 AND token_ticker = $2
              AND (withdrawals_enabled = FALSE OR credits_enabled = FALSE)
         )",
    )
    .bind(venue)
    .bind(token)
    .fetch_one(&state.db.postgres)
    .await?;
    let min_sources = policy
        .as_ref()
        .map(|row| row.min_sources as i64)
        .unwrap_or(2);
    let source_count = sources.len() as i64;
    let has_tier = |tier: &str| {
        addresses
            .iter()
            .any(|row| row.get::<String, _>("tier") == tier && row.get::<bool, _>("active"))
    };
    let mut missing = Vec::new();
    if policy.is_none() {
        missing.push("policy");
    }
    if source_count < min_sources {
        missing.push("sources");
    }
    if !has_tier("hot") {
        missing.push("hot");
    }
    if !has_tier("cold") {
        missing.push("cold");
    }
    if !has_tier("treasury") {
        missing.push("treasury");
    }
    use crate::custody::adapter;
    let mut cluster_addresses = Vec::new();
    if let Some(row) = policy.as_ref() {
        match adapter::Declaration::of(row) {
            Ok(declaration) if declaration.adapter().is_ok() => {
                if declaration.family.is_real() {
                    if sources
                        .iter()
                        .any(|source| source.get::<Option<String>, _>("rpc_url").is_none())
                    {
                        missing.push("rpc");
                    }
                    if adapter::keys::load(&state.db.postgres).await?.is_none() {
                        missing.push("cluster_key");
                    } else {
                        for tier in adapter::keys::TIERS {
                            let (address, _) =
                                adapter::cluster_address(&state.db, row, tier).await?;
                            cluster_addresses
                                .push(serde_json::json!({ "tier": tier, "address": address }));
                        }
                    }
                }
            }
            _ => missing.push("adapter"),
        }
    }
    Ok(Json(serde_json::json!({
        "token": token,
        "credits_enabled": controls.as_ref().map(|row| row.credits_enabled),
        "withdrawals_enabled": controls.as_ref().map(|row| row.withdrawals_enabled),
        "min_sources": min_sources,
        "address_pattern": policy.as_ref().map(|row| row.address_pattern.clone()),
        "network": policy.as_ref().map(|row| row.network.clone()),
        "network_id": policy.as_ref().map(|row| row.network_id.clone()),
        "contract": policy.as_ref().and_then(|row| row.contract.clone()),
        "sources": sources.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "name": row.get::<String, _>("name"),
            "rpc_url": row.get::<Option<String>, _>("rpc_url").map(|url| adapter::rpc::redact(&url)),
        })).collect::<Vec<_>>(),
        "cluster_addresses": cluster_addresses,
        "requires_memo": policy.as_ref().map(|row| row.requires_memo),
        "recon_max_age_seconds": policy.as_ref().map(|row| row.recon_max_age_seconds),
        "settings": policy.as_ref().map(|row| serde_json::json!({
            "confirmations_credit": row.confirmations_credit.to_string(),
            "confirmations_final": row.confirmations_final.to_string(),
            "dust_atoms": row.dust_atoms.to_string(),
            "min_withdrawal_atoms": row.min_withdrawal_atoms.to_string(),
            "gas_atoms": row.gas_atoms.to_string(),
            "hot_per_tx": row.hot_per_tx.to_string(),
            "hot_daily": row.hot_daily.to_string(),
            "warm_per_tx": row.warm_per_tx.to_string(),
            "warm_daily": row.warm_daily.to_string(),
            "account_per_tx": row.account_per_tx.to_string(),
            "account_daily": row.account_daily.to_string(),
            "recon_tolerance_atoms": row.recon_tolerance_atoms.to_string(),
            "address_pattern": row.address_pattern,
        })),
        "addresses": addresses.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "tier": row.get::<String, _>("tier"),
            "address": row.get::<String, _>("address"),
            "active": row.get::<bool, _>("active"),
        })).collect::<Vec<_>>(),
        "missing": missing,
        "ready": missing.is_empty(),
        "halted": halted,
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChainSourceRequest {
    pub token: String,
    pub name: String,
    pub rpc_url: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/assets/sources", request_body = ChainSourceRequest, responses((status = 200, description = "Chain source inserted")), tag = "ops")]
pub async fn insert_chain_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ChainSourceRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    if let Err(message) = crate::kyc::validate_reason(request.reason.trim()) {
        return Err(ExchangeError::InvalidParameter { message });
    }
    let token = chain_token(&request.token)?;
    let rpc_url = request
        .rpc_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(url) = rpc_url {
        crate::custody::adapter::rpc::check_url(url)?;
    }
    let payload = serde_json::json!({
        "token": request.token,
        "name": request.name,
        "rpc_url": request.rpc_url,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "chain_source",
        &format!("{}:{}", token, request.name.trim()),
        "market",
        "reconciliation",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT chain_source_insert_ops($1, $2, $3, $4, $5, $6, $7)")
                .bind(crate::venue::id())
                .bind(token)
                .bind(request.name.trim())
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(request.reason.trim())
                .bind(rpc_url)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct OperatingAddressRequest {
    pub token: String,
    pub tier: String,
    pub address: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/assets/addresses", request_body = OperatingAddressRequest, responses((status = 200, description = "Operating address inserted")), tag = "ops")]
pub async fn insert_operating_address(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<OperatingAddressRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    if let Err(message) = crate::kyc::validate_reason(request.reason.trim()) {
        return Err(ExchangeError::InvalidParameter { message });
    }
    let token = chain_token(&request.token)?;
    let (address, key_path) = crate::custody::adapter::accept_operating_address(
        &db,
        token,
        request.tier.trim(),
        request.address.trim(),
    )
    .await?;
    let payload = serde_json::json!({
        "token": request.token,
        "tier": request.tier,
        "address": request.address,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "operating_address",
        &format!("{}:{}", token, request.tier.trim()),
        "market",
        "reconciliation",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar(
                "SELECT operating_address_insert_ops($1, $2, $3::wallet_tier, $4, $5, $6, $7, $8)",
            )
            .bind(crate::venue::id())
            .bind(token)
            .bind(request.tier.trim())
            .bind(address)
            .bind(pair.actor_a)
            .bind(pair.actor_b)
            .bind(request.reason.trim())
            .bind(key_path)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CustodyEnableRequest {
    pub token: String,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/assets/custody", request_body = CustodyEnableRequest, responses((status = 200, description = "Chain custody enabled")), tag = "ops")]
pub async fn enable_asset_custody(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CustodyEnableRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    if let Err(message) = crate::kyc::validate_reason(request.reason.trim()) {
        return Err(ExchangeError::InvalidParameter { message });
    }
    let token = chain_token(&request.token)?;
    sqlx::query("SELECT custody_enable_ops($1, $2, $3, $4)")
        .bind(crate::venue::id())
        .bind(token)
        .bind(session.staff_id)
        .bind(request.reason.trim())
        .execute(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "enabled": true })))
}
