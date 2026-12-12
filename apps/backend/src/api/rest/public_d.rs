//! Public reads added in phase D: disclosures, procedures, complaints.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth;
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::ops;

#[derive(Debug, Deserialize, ToSchema)]
pub struct ComplaintRequest {
    pub subject: String,
    pub body: String,
}

#[utoipa::path(
    get,
    path = "/api/disclosures",
    responses((status = 200, description = "Published disclosures")),
    tag = "disclosures"
)]
pub async fn list_disclosures(
    State(state): State<crate::AppState>,
) -> Result<Json<serde_json::Value>> {
    let rows = sqlx::query(
        "SELECT id, kind, title, published_at, drill FROM disclosures
         WHERE venue_id = $1 AND published_at IS NOT NULL
         ORDER BY published_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "disclosures": rows.iter().map(disclosure_summary).collect::<Vec<_>>()
    })))
}

#[utoipa::path(
    get,
    path = "/api/disclosures/{id}",
    params(("id" = Uuid, Path, description = "Disclosure id")),
    responses((status = 200, description = "One published disclosure"), (status = 404, body = ErrorResponse)),
    tag = "disclosures"
)]
pub async fn get_disclosure(
    State(state): State<crate::AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    let row = sqlx::query(
        "SELECT id, kind, title, body, published_at, incident_id, drill FROM disclosures
         WHERE id = $1 AND venue_id = $2 AND published_at IS NOT NULL",
    )
    .bind(id)
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?
    .ok_or(ExchangeError::NotFound)?;
    let mut value = disclosure_summary(&row);
    value["body"] = serde_json::Value::String(row.try_get("body").unwrap_or_default());
    if row.get::<String, _>("kind") == "incident" {
        if let Some(incident_id) = row.get::<Option<Uuid>, _>("incident_id") {
            let events = sqlx::query(
                "SELECT kind, at FROM incident_events WHERE incident_id = $1 ORDER BY id",
            )
            .bind(incident_id)
            .fetch_all(&state.db.postgres)
            .await?;
            value["timeline"] = serde_json::json!(events
                .iter()
                .map(|event| serde_json::json!({
                    "kind": event.get::<String, _>("kind"),
                    "at": event.get::<chrono::DateTime<chrono::Utc>, _>("at"),
                }))
                .collect::<Vec<_>>());
        }
    }
    Ok(Json(value))
}

#[utoipa::path(
    get,
    path = "/api/venue",
    responses((status = 200, description = "Venue flags")),
    tag = "venue"
)]
pub async fn venue(State(state): State<crate::AppState>) -> Result<Json<serde_json::Value>> {
    let row = sqlx::query(
        "SELECT v.regime::text AS regime, v.quote_ticker, v.quote_kind::text AS quote_kind,
                v.data_region, c.pilot_open, c.house_enabled,
                (
                    SELECT mode::text FROM liquidity_permits
                    WHERE venue_id = v.id
                    ORDER BY effective_at DESC
                    LIMIT 1
                ) AS liquidity_mode
         FROM venues v
         LEFT JOIN venue_controls c ON c.venue_id = v.id
         WHERE v.id = $1",
    )
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?;
    let (pilot_open, house_enabled, regime, quote_ticker, quote_kind, data_region, liquidity_mode) =
        match row {
            Some(row) => (
                row.try_get("pilot_open").unwrap_or(false),
                row.try_get("house_enabled").unwrap_or(false),
                row.try_get::<Option<String>, _>("regime")
                    .ok()
                    .flatten(),
                row.try_get::<Option<String>, _>("quote_ticker")
                    .ok()
                    .flatten(),
                row.try_get::<Option<String>, _>("quote_kind")
                    .ok()
                    .flatten(),
                row.try_get::<Option<String>, _>("data_region")
                    .ok()
                    .flatten(),
                row.try_get::<Option<String>, _>("liquidity_mode")
                    .ok()
                    .flatten(),
            ),
            None => (false, false, None, None, None, None, None),
        };
    Ok(Json(serde_json::json!({
        "venue_id": crate::venue::id(),
        "pilot_open": pilot_open,
        "house_enabled": house_enabled,
        "regime": regime,
        "quote_ticker": quote_ticker,
        "quote_kind": quote_kind,
        "data_region": data_region,
        "liquidity_mode": liquidity_mode,
    })))
}

fn disclosure_summary(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.get::<Uuid, _>("id"),
        "kind": row.get::<String, _>("kind"),
        "title": row.get::<Option<String>, _>("title"),
        "published_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("published_at"),
        "drill": row.try_get::<bool, _>("drill").unwrap_or(false),
    })
}

#[utoipa::path(
    get,
    path = "/api/procedures",
    responses((status = 200, description = "Issued public procedures")),
    tag = "procedures"
)]
pub async fn list_procedures(
    State(state): State<crate::AppState>,
) -> Result<Json<serde_json::Value>> {
    let rows = issued(&state).await?;
    let procedures: Vec<_> = rows
        .into_iter()
        .filter(|(code, _)| ops::procedure_public(code))
        .map(|(code, _)| serde_json::json!({ "code": code }))
        .collect();
    Ok(Json(serde_json::json!({ "procedures": procedures })))
}

#[utoipa::path(
    get,
    path = "/api/procedures/{code}",
    params(("code" = String, Path, description = "Procedure code")),
    responses((status = 200, description = "Issued markdown"), (status = 404, body = ErrorResponse)),
    tag = "procedures"
)]
pub async fn get_procedure(
    State(state): State<crate::AppState>,
    Path(code): Path<String>,
) -> Result<Json<serde_json::Value>> {
    if !ops::procedure_public(&code) {
        return Err(ExchangeError::NotFound);
    }
    let rows = issued(&state).await?;
    let Some((_, hash)) = rows.into_iter().find(|(item, _)| item == &code) else {
        return Err(ExchangeError::NotFound);
    };
    let body = ops::read_procedure(&code)?;
    if ops::sha256(&body).as_slice() != hash.as_slice() {
        return Err(ExchangeError::Internal(
            "issued procedure does not match the file".into(),
        ));
    }
    Ok(Json(serde_json::json!({
        "code": code,
        "body": String::from_utf8_lossy(&body),
    })))
}

async fn issued(state: &crate::AppState) -> Result<Vec<(String, Vec<u8>)>> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (code) code, body_sha256
         FROM procedure_versions
         WHERE venue_id = $1 AND status = 'issued'
         ORDER BY code, created_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(rows
        .iter()
        .map(|row| (row.get("code"), row.get("body_sha256")))
        .collect())
}

#[utoipa::path(
    post,
    path = "/api/complaints",
    request_body = ComplaintRequest,
    responses((status = 200, description = "Complaint opened"), (status = 401, body = ErrorResponse)),
    tag = "complaints"
)]
pub async fn open_complaint(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(request): Json<ComplaintRequest>,
) -> Result<Json<serde_json::Value>> {
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    if request.subject.chars().count() == 0
        || request.subject.chars().count() > 120
        || request.body.chars().count() == 0
        || request.body.chars().count() > 4000
    {
        return Err(ExchangeError::InvalidParameter {
            message: "subject or body length".into(),
        });
    }
    let code = format!("KN-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO complaints (venue_id, account_id, code, subject, body)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(crate::venue::id())
    .bind(account.id)
    .bind(&code)
    .bind(&request.subject)
    .bind(&request.body)
    .fetch_one(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({ "id": id, "code": code })))
}

#[utoipa::path(
    get,
    path = "/api/complaints",
    responses((status = 200, description = "Own complaints"), (status = 401, body = ErrorResponse)),
    tag = "complaints"
)]
pub async fn list_complaints(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    Ok(Json(serde_json::json!({
        "complaints": complaint_rows(&state, Some(account.id), None).await?
    })))
}

#[utoipa::path(
    get,
    path = "/api/complaints/{id}",
    params(("id" = Uuid, Path, description = "Complaint id")),
    responses((status = 200, description = "Own complaint"), (status = 404, body = ErrorResponse)),
    tag = "complaints"
)]
pub async fn get_complaint(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let rows = complaint_rows(&state, Some(account.id), Some(id)).await?;
    rows.into_iter()
        .next()
        .map(Json)
        .ok_or(ExchangeError::ComplaintNotFound)
}

async fn complaint_rows(
    state: &crate::AppState,
    account_id: Option<Uuid>,
    id: Option<Uuid>,
) -> Result<Vec<serde_json::Value>> {
    let rows = sqlx::query(
        "SELECT c.id, c.code, c.subject, c.body, c.opened_at,
                (SELECT kind FROM complaint_events e WHERE e.complaint_id = c.id ORDER BY id DESC LIMIT 1) AS kind,
                (SELECT result FROM complaint_events e WHERE e.complaint_id = c.id AND e.kind = 'resolved' ORDER BY id DESC LIMIT 1) AS result,
                (SELECT deadline_days FROM complaint_parameters WHERE venue_id = c.venue_id AND effective_at <= c.opened_at ORDER BY effective_at DESC LIMIT 1) AS deadline_days
         FROM complaints c
         WHERE c.venue_id = $1
           AND ($2::uuid IS NULL OR c.account_id = $2)
           AND ($3::uuid IS NULL OR c.id = $3)
         ORDER BY c.opened_at DESC",
    )
    .bind(crate::venue::id())
    .bind(account_id)
    .bind(id)
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(rows
        .iter()
        .map(|row| {
            let opened: chrono::DateTime<chrono::Utc> = row.get("opened_at");
            let days: Option<i32> = row.get("deadline_days");
            let due = opened + chrono::Duration::days(i64::from(days.unwrap_or(15)));
            serde_json::json!({
                "id": row.get::<Uuid, _>("id"),
                "code": row.get::<String, _>("code"),
                "subject": row.get::<String, _>("subject"),
                "body": row.get::<String, _>("body"),
                "opened_at": opened,
                "due_at": due,
                "state": row.get::<Option<String>, _>("kind").unwrap_or_else(|| "open".into()),
                "result": row.get::<Option<String>, _>("result"),
            })
        })
        .collect())
}
