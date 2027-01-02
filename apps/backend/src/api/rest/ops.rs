//! Staff routes. This router is mounted only on `OPS_ADDR`.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::errors::{ExchangeError, Result};
use crate::kyc::{self, documents};
use crate::ops::{self, StaffSession};
use crate::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/ops/session",
            post(open_session)
                .delete(close_session)
                .get(session_profile),
        )
        .route("/ops/kyc/queue", get(kyc_queue))
        .route("/ops/kyc/view", post(kyc_view))
        .route("/ops/kyc/screen", post(kyc_screen))
        .route("/ops/kyc/decide", post(kyc_decide))
        .route("/ops/withdrawals", get(list_withdrawals))
        .route("/ops/withdrawals/approve", post(approve_withdrawal))
        .route(
            "/ops/withdrawals/{id}",
            get(super::ops_crud::withdrawal_detail),
        )
        .route(
            "/ops/addresses/screen",
            get(list_address_screenings).post(address_screen),
        )
        .route(
            "/ops/markets",
            get(list_markets).post(super::ops_crud::create_market),
        )
        .route("/ops/markets/status", post(market_status))
        .route("/ops/markets/cancel-open", post(cancel_open))
        .route(
            "/ops/markets/params",
            post(super::ops_crud::insert_market_params),
        )
        .route("/ops/markets/edit", post(super::ops_crud::edit_market))
        .route("/ops/markets/remove", post(super::ops_crud::remove_market))
        .route("/ops/markets/{*id}", get(super::ops_crud::market_detail))
        .route("/ops/book/halt", post(book_halt))
        .route("/ops/book/resume", post(book_resume))
        .route("/ops/halts/clear", post(halt_clear))
        .route("/ops/fees", get(list_fees))
        .route("/ops/fees/propose", post(fee_propose))
        .route("/ops/fees/approve", post(fee_approve))
        .route("/ops/sweeps", post(sweep).get(list_sweeps))
        .route("/ops/surveillance", get(list_alerts))
        .route("/ops/surveillance/disposition", post(dispose_alert))
        .route("/ops/surveillance/{id}", get(super::ops_crud::alert_detail))
        .route("/ops/accounts/close-only", post(close_only))
        .route(
            "/ops/accounts/risk-limits",
            post(super::ops_crud::insert_account_risk),
        )
        .route("/ops/accounts/{id}", get(super::ops_crud::account_detail))
        .route("/ops/complaints", get(list_complaints))
        .route("/ops/complaints/assign", post(assign_complaint))
        .route("/ops/complaints/resolve", post(resolve_complaint))
        .route(
            "/ops/complaints/{id}",
            get(super::ops_crud::complaint_detail),
        )
        .route(
            "/ops/procedures",
            post(insert_procedure).get(list_procedures),
        )
        .route(
            "/ops/disclosures",
            post(publish_disclosure).get(list_disclosures),
        )
        .route("/ops/incidents", post(open_incident).get(list_incidents))
        .route("/ops/incidents/note", post(incident_note))
        .route("/ops/reports/monthly", post(monthly_report))
        .route("/ops/exports/retention", post(retention_export))
        .route("/ops/exports/licensing", post(licensing_export))
        .route("/ops/staff", get(list_staff).post(create_staff))
        .route("/ops/staff/roles", post(grant_role))
        .route("/ops/staff/disable", post(super::ops_crud::staff_disable))
        .route("/ops/staff/subject", post(super::ops_crud::staff_subject))
        .route("/ops/staff/{id}/roles", get(super::ops_crud::staff_roles))
        .route("/ops/reconciliation", get(reconciliation))
        .route("/ops/fiat/unmatched", get(list_unmatched))
        .route("/ops/fiat/unmatched/rematch", post(rematch_unmatched))
        .route("/ops/fiat/unmatched/refund", post(refund_unmatched))
        .route("/ops/dual", get(dual_pending))
        .route("/ops/today", get(today))
        .route("/ops/engineering", get(engineering))
        .route("/ops/pilot", get(pilot_status).post(pilot_arm))
        .route("/ops/pilot/authorization", post(pilot_authorization))
        .route("/ops/pilot/drill", post(pilot_drill))
        .route(
            "/ops/house",
            get(super::ops_crud::house_status).post(house_open),
        )
        .route(
            "/ops/assets",
            get(super::ops_crud::list_assets).post(super::ops_crud::create_asset),
        )
        .route(
            "/ops/assets/policies",
            post(super::ops_crud::insert_asset_policy),
        )
        .route("/ops/assets/edit", post(super::ops_crud::edit_asset))
        .route("/ops/assets/remove", post(super::ops_crud::remove_asset))
        .route(
            "/ops/assets/{ticker}/draft",
            get(super::ops_crud::asset_draft),
        )
        .route("/ops/assets/go-live", post(go_live))
        .route(
            "/ops/assets/{ticker}/policies",
            get(super::ops_crud::asset_policies),
        )
        .route(
            "/ops/assets/{ticker}/custody",
            get(super::ops_crud::asset_custody),
        )
        .route(
            "/ops/assets/sources",
            post(super::ops_crud::insert_chain_source),
        )
        .route(
            "/ops/assets/addresses",
            post(super::ops_crud::insert_operating_address),
        )
        .route(
            "/ops/assets/custody",
            post(super::ops_crud::enable_asset_custody),
        )
        .route("/ops/daily-close", post(daily_close))
        .route("/ops/filings", post(file_report))
        .route("/ops/pool", get(pool_status).post(pool_sweep))
        .route(
            "/ops/venue/banks",
            get(super::ops_crud::list_venue_banks).post(super::ops_crud::insert_venue_bank),
        )
        .route("/ops/venue/fiat", post(super::ops_crud::enable_venue_fiat))
        .route(
            "/ops/venue/fiat-feed",
            get(super::ops_crud::get_venue_fiat_feed).post(super::ops_crud::insert_venue_fiat_feed),
        )
        .route("/ops/venue/seal", post(seal_venue))
        .route("/ops/foreign/authorization", post(foreign_authorization))
        .route("/ops/foreign/arm", post(foreign_arm))
        .route("/ops/tax/policies", post(tax_policy))
        .route("/ops/liquidity/permits", post(liquidity_permit))
        .route("/ops/reports/local", post(local_report))
        .route("/ops/parameters", get(parameters))
        .route(
            "/ops/parameters/history",
            get(super::ops_crud::parameters_history),
        )
        .route(
            "/ops/parameters/surveillance",
            post(super::ops_crud::insert_surveillance),
        )
        .route(
            "/ops/parameters/complaints",
            post(super::ops_crud::insert_complaints),
        )
        .route("/ops/parameters/tax", post(super::ops_crud::insert_tax))
        .route(
            "/ops/parameters/compliance",
            post(super::ops_crud::insert_compliance),
        )
        .route(
            "/ops/parameters/fx-rate",
            post(super::ops_crud::insert_fx_rate),
        )
        .route(
            "/ops/parameters/price-mark",
            post(super::ops_crud::insert_price_mark),
        )
        .route(
            "/ops/parameters/risk-caps",
            post(super::ops_crud::insert_risk_caps),
        )
        .route(
            "/ops/parameters/circuit",
            post(super::ops_crud::insert_circuit),
        )
        .route(
            "/ops/parameters/market-risk",
            post(super::ops_crud::insert_market_risk),
        )
        .route(
            "/ops/parameters/house-limits",
            post(super::ops_crud::insert_house_limits),
        )
        .route(
            "/ops/parameters/user-bots",
            post(super::ops_crud::insert_user_bots),
        )
        .route("/ops/risk/today", get(super::ops_crud::risk_today))
        .route("/ops/audit", get(super::ops_crud::audit))
        .route("/ops/stats", get(book_stats))
}

fn raised(error: sqlx::Error) -> ExchangeError {
    ExchangeError::from_raised(error)
}

#[derive(Debug, Deserialize)]
pub struct DualQuery {
    pub kind: Option<String>,
    pub target: Option<String>,
}

#[utoipa::path(get, path = "/ops/dual", responses((status = 200, description = "Open two-person request")), tag = "ops")]
pub async fn dual_pending(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DualQuery>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let pending = match (query.kind.as_deref(), query.target.as_deref()) {
        (Some(kind), Some(target)) if !kind.is_empty() && !target.is_empty() => {
            ops::dual::pending(&state.db, kind, target).await?
        }
        _ => None,
    };
    Ok(Json(serde_json::json!({
        "pending": pending,
        "open": ops::dual::open_list(&state.db, &session, query.kind.as_deref()).await?,
    })))
}

fn profile(session: &StaffSession) -> serde_json::Value {
    serde_json::json!({
        "staff_id": session.staff_id,
        "display_name": session.display_name,
        "venue_id": session.venue_id,
        "roles": session.roles,
        "expires_at": session.expires_at,
        "may_approve": session.may_approve,
    })
}

async fn bearer(state: &AppState, headers: &HeaderMap) -> Result<StaffSession> {
    ops::staff_from_bearer(&state.db, headers).await
}

async fn role(state: &AppState, headers: &HeaderMap, name: &str) -> Result<StaffSession> {
    let session = bearer(state, headers).await?;
    ops::require_role(&session, name)?;
    Ok(session)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SessionRequest {
    pub signing_address: String,
    pub nonce: String,
    pub issued_at: i64,
    pub signature: String,
}

#[utoipa::path(post, path = "/ops/session", request_body = SessionRequest, responses((status = 200, description = "Staff session")), tag = "ops")]
pub async fn open_session(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(request): Json<SessionRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = ops::open_staff_session(
        &state.db,
        &request.signing_address.clone(),
        &request.nonce.clone(),
        request.issued_at,
        &request.signature.clone(),
        Some(&addr.ip().to_string()),
    )
    .await?;
    let mut body = profile(&session);
    body["token"] = serde_json::Value::String(session.token);
    Ok(Json(body))
}

#[utoipa::path(delete, path = "/ops/session", responses((status = 200, description = "Revoked")), tag = "ops")]
pub async fn close_session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    ops::revoke_staff_session(&state.db, &headers).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[utoipa::path(get, path = "/ops/session", responses((status = 200, description = "Current staff")), tag = "ops")]
pub async fn session_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    Ok(Json(profile(&bearer(&state, &headers).await?)))
}

#[utoipa::path(
    get,
    path = "/ops/kyc/queue",
    params(super::ops_crud::ListQuery),
    responses((status = 200, description = "In review")),
    tag = "ops"
)]
pub async fn kyc_queue(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<super::ops_crud::ListQuery>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "kyc").await?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = sqlx::query(
        "SELECT a.id, p.kind::text AS kind, ka.submitted_at,
                (SELECT sr.outcome::text FROM screening_results sr
                 WHERE sr.application_id = ka.id ORDER BY sr.at DESC LIMIT 1) AS screening
         FROM accounts a
         LEFT JOIN parties p ON p.id = a.party_id
         LEFT JOIN LATERAL (
             SELECT id, submitted_at FROM kyc_applications
             WHERE account_id = a.id ORDER BY submitted_at DESC LIMIT 1
         ) ka ON TRUE
         WHERE a.venue_id = $1 AND a.status = 'in_review'
           AND ($2::text IS NULL OR (SELECT sr.outcome::text FROM screening_results sr
                 WHERE sr.application_id = ka.id ORDER BY sr.at DESC LIMIT 1) = $2)
           AND ($3::uuid IS NULL OR a.id > $3)
         ORDER BY ka.submitted_at NULLS LAST, a.id
         LIMIT $4",
    )
    .bind(crate::venue::id())
    .bind(query.screening.as_deref())
    .bind(
        query
            .cursor
            .as_ref()
            .and_then(|value| Uuid::parse_str(value).ok()),
    )
    .bind(limit)
    .fetch_all(&state.db.postgres)
    .await?;
    let queue: Vec<_> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "account_id": row.get::<Uuid, _>("id"),
                "party_kind": row.get::<Option<String>, _>("kind"),
                "submitted_at": row.get::<Option<DateTime<Utc>>, _>("submitted_at"),
                "screening": row.get::<Option<String>, _>("screening"),
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "queue": queue })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AccountRequest {
    pub account_id: Uuid,
}

#[utoipa::path(post, path = "/ops/kyc/view", request_body = AccountRequest, responses((status = 200, description = "Decrypted dossier")), tag = "ops")]
pub async fn kyc_view(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AccountRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "kyc").await?;
    let account = state.db.get_account(request.account_id).await?;
    if account.venue_id != crate::venue::id() {
        return Err(ExchangeError::NotFound);
    }
    let docs = state.db.unattached_kyc_documents(account.id).await?;
    let attached = match state.db.latest_kyc_application(account.id).await? {
        Some(application) => {
            state
                .db
                .kyc_documents_for_application(application.id)
                .await?
        }
        None => Vec::new(),
    };
    let mut documents_out = Vec::new();
    let keys = kyc::keys().ok();
    let store = documents::DocumentStore::from_env().ok();
    for document in docs.iter().chain(attached.iter()) {
        let mut item = serde_json::json!({
            "id": document.id,
            "kind": document.kind,
            "content_type": document.content_type,
            "plaintext_sha256": hex::encode(&document.plaintext_sha256),
        });
        if let (Some(keys), Some(store)) = (keys.as_ref(), store.as_ref()) {
            if let Ok(bytes) = documents::read_in(keys, store, account.id, document.id).await {
                item["bytes_base64"] = serde_json::Value::String(
                    base64::engine::general_purpose::STANDARD.encode(bytes),
                );
            }
        }
        documents_out.push(item);
    }
    let screening = if let Some(application) = state.db.latest_kyc_application(account.id).await? {
        state.db.screening_results(application.id).await?
    } else {
        Vec::new()
    };
    let dossier = if let Some(keys) = keys.as_ref() {
        Some(kyc::applications::load_view(&state.db, keys, &account).await?)
    } else {
        None
    };
    sqlx::query(
        "INSERT INTO audit_log (actor_staff_id, action, detail) VALUES ($1, 'kyc_view', $2)",
    )
    .bind(session.staff_id)
    .bind(serde_json::json!({
        "account_id": account.id,
        "documents": documents_out.iter().map(|item| serde_json::json!({
            "id": item["id"],
            "kind": item["kind"],
        })).collect::<Vec<_>>(),
    }))
    .execute(&state.db.postgres)
    .await
    .map_err(raised)?;
    Ok(Json(serde_json::json!({
        "account_id": account.id,
        "status": account.status,
        "party_kind": account.investor_class,
        "screening": screening.iter().map(|row| serde_json::json!({
            "outcome": row.outcome,
            "list_name": row.list_name,
        })).collect::<Vec<_>>(),
        "submitted_at": dossier.as_ref().and_then(|view| view.submitted_at),
        "fields": dossier.as_ref().map(|view| &view.fields),
        "beneficial_owners": dossier.as_ref().map(|view| &view.beneficial_owners),
        "documents": documents_out,
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ScreenRequest {
    pub account_id: Uuid,
    pub outcome: String,
    pub list_name: Option<String>,
    pub list_version: Option<String>,
    pub notes: Option<String>,
}

#[utoipa::path(post, path = "/ops/kyc/screen", request_body = ScreenRequest, responses((status = 200, description = "Screening recorded")), tag = "ops")]
pub async fn kyc_screen(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ScreenRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "kyc").await?;
    let account = state.db.get_account(request.account_id).await?;
    if account.venue_id != crate::venue::id() {
        return Err(ExchangeError::NotFound);
    }
    let outcome = request.outcome.trim();
    if !matches!(
        outcome,
        "clear" | "hit_sanctions" | "hit_pep" | "inconclusive"
    ) {
        return Err(ExchangeError::InvalidParameter {
            message: "outcome must be clear, hit_sanctions, hit_pep, or inconclusive".to_string(),
        });
    }
    let list_name = request
        .list_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("manual");
    let default_version = Utc::now().format("%Y-%m-%d").to_string();
    let list_version = request
        .list_version
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default_version.as_str());
    let notes = request
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(notes) = notes {
        if let Err(message) = kyc::validate_reason(notes) {
            return Err(ExchangeError::InvalidParameter { message });
        }
    }
    let application = state
        .db
        .latest_kyc_application(account.id)
        .await?
        .ok_or(ExchangeError::KycIncomplete)?;
    let id = state
        .db
        .insert_screening_result(&crate::db::kyc::NewScreeningResult {
            application_id: application.id,
            list_name,
            list_version,
            outcome,
            decided_by: session.staff_id,
            notes,
        })
        .await?;
    sqlx::query(
        "INSERT INTO audit_log (actor_staff_id, action, detail) VALUES ($1, 'kyc_screen', $2)",
    )
    .bind(session.staff_id)
    .bind(serde_json::json!({
        "account_id": account.id,
        "application_id": application.id,
        "outcome": outcome,
    }))
    .execute(&state.db.postgres)
    .await
    .map_err(raised)?;
    Ok(Json(serde_json::json!({
        "id": id,
        "application_id": application.id,
        "outcome": outcome,
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DecideRequest {
    pub account_id: Uuid,
    pub status: String,
    pub reason: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/kyc/decide", request_body = DecideRequest, responses((status = 200, description = "Status applied")), tag = "ops")]
pub async fn kyc_decide(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<DecideRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let kyc = session.roles.iter().any(|role| role == "kyc");
    let compliance = session.roles.iter().any(|role| role == "compliance");
    if request.status == "restricted" && compliance && !kyc {
        let flagged: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM surveillance_alerts
                WHERE venue_id = $1 AND detail->>'account_id' = $2)",
        )
        .bind(crate::venue::id())
        .bind(request.account_id.to_string())
        .fetch_one(&db.postgres)
        .await?;
        if !flagged {
            return Err(ExchangeError::RoleForbidden);
        }
    } else if !kyc {
        return Err(ExchangeError::RoleForbidden);
    }
    // KYC reject returns the account to draft so the customer can resubmit.
    // The application row stores decision = rejected; account_status has no rejected value.
    let status = if request.status == "rejected" {
        "draft"
    } else {
        request.status.as_str()
    };
    let payload = serde_json::json!({
        "account_id": request.account_id,
        "status": request.status,
        "reason": request.reason,
    });
    let target = format!("{}:{}", request.account_id, request.status);
    if ops::dual::pending(&db, "kyc_decide", &target)
        .await?
        .is_some()
    {
        ops::dual::run(
            &db,
            &session,
            "kyc_decide",
            &target,
            "kyc",
            "kyc",
            &payload,
            request.reason.trim().to_string(),
            |pair, db| async move {
                sqlx::query("SELECT apply_account_status_pair($1, $2::account_status, $3, $4, $5)")
                    .bind(request.account_id)
                    .bind(status)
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
    } else {
        match sqlx::query("SELECT apply_account_status($1, $2::account_status, $3, $4)")
            .bind(request.account_id)
            .bind(status)
            .bind(session.staff_id)
            .bind(&request.reason)
            .execute(&db.postgres)
            .await
        {
            Ok(_) => {}
            Err(error) => {
                let mapped = raised(error);
                if matches!(mapped, ExchangeError::ApprovalNeedsSecond) {
                    ops::dual::seat(
                        &db,
                        &session,
                        "kyc_decide",
                        &target,
                        "kyc",
                        "kyc",
                        &payload,
                        request.reason.trim().to_string(),
                    )
                    .await?;
                }
                return Err(mapped);
            }
        }
    }
    state.db.forget_account_sessions(request.account_id).await;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[utoipa::path(
    get,
    path = "/ops/withdrawals",
    params(super::ops_crud::ListQuery),
    responses((status = 200, description = "Withdrawal queue")),
    tag = "ops"
)]
pub async fn list_withdrawals(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<super::ops_crud::ListQuery>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "withdrawals").await?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = sqlx::query(
        "SELECT id, token_ticker, amount::text AS amount, destination, status::text AS status, created_at, approver_a
         FROM withdrawal_requests
         WHERE venue_id = $1
           AND ($2::text IS NULL OR status::text = $2)
           AND ($3::uuid IS NULL OR id < $3)
         ORDER BY created_at DESC, id DESC
         LIMIT $4",
    )
    .bind(crate::venue::id())
    .bind(query.status.as_deref())
    .bind(query.cursor.as_ref().and_then(|value| Uuid::parse_str(value).ok()))
    .bind(limit)
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "withdrawals": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "token": row.get::<String, _>("token_ticker"),
            "amount": row.get::<String, _>("amount"),
            "destination": row.get::<String, _>("destination"),
            "status": row.get::<String, _>("status"),
            "created_at": row.get::<DateTime<Utc>, _>("created_at"),
            "approver_a": row.get::<Option<Uuid>, _>("approver_a").map(|id| id.simple().to_string()[..8].to_string()),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct IdRequest {
    pub id: Uuid,
}

#[utoipa::path(post, path = "/ops/withdrawals/approve", request_body = IdRequest, responses((status = 200, description = "Approval recorded")), tag = "ops")]
pub async fn approve_withdrawal(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<IdRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "withdrawals").await?;
    let status =
        crate::custody::withdrawals::approve(&state.db, request.id, session.staff_id).await?;
    Ok(Json(serde_json::json!({ "status": status })))
}

fn can_screen_address(session: &StaffSession) -> bool {
    session
        .roles
        .iter()
        .any(|name| name == "compliance" || name == "withdrawals")
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddressScreenRequest {
    pub token: String,
    pub address: String,
    pub outcome: String,
    pub list_name: Option<String>,
    pub list_version: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AddressScreenQuery {
    pub token: Option<String>,
    pub address: Option<String>,
    pub limit: Option<i64>,
}

#[utoipa::path(post, path = "/ops/addresses/screen", request_body = AddressScreenRequest, responses((status = 200, description = "Address screening recorded")), tag = "ops")]
pub async fn address_screen(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AddressScreenRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !can_screen_address(&session) {
        return Err(ExchangeError::RoleForbidden);
    }
    let token = request.token.trim();
    let address = request.address.trim();
    let outcome = request.outcome.trim();
    if token.is_empty() || address.is_empty() {
        return Err(ExchangeError::InvalidParameter {
            message: "token and address are required".to_string(),
        });
    }
    if token == "VND" {
        return Err(ExchangeError::InvalidParameter {
            message: "VND has no chain address to screen".to_string(),
        });
    }
    if !matches!(
        outcome,
        "clear" | "hit_sanctions" | "hit_pep" | "inconclusive"
    ) {
        return Err(ExchangeError::InvalidParameter {
            message: "outcome must be clear, hit_sanctions, hit_pep, or inconclusive".to_string(),
        });
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM tokens WHERE ticker = $1)")
        .bind(token)
        .fetch_one(&state.db.postgres)
        .await
        .map_err(raised)?;
    if !exists {
        return Err(ExchangeError::NotFound);
    }
    let list_name = request
        .list_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("sanctions");
    let default_version = Utc::now().format("%Y-%m-%d").to_string();
    let list_version = request
        .list_version
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default_version.as_str());
    let id = crate::custody::withdrawals::screen_address(
        &state.db,
        session.staff_id,
        token,
        address,
        list_name,
        list_version,
        outcome,
    )
    .await?;
    sqlx::query(
        "INSERT INTO audit_log (actor_staff_id, action, detail) VALUES ($1, 'address_screen', $2)",
    )
    .bind(session.staff_id)
    .bind(serde_json::json!({
        "token": token,
        "address": address,
        "outcome": outcome,
        "list_name": list_name,
        "list_version": list_version,
    }))
    .execute(&state.db.postgres)
    .await
    .map_err(raised)?;
    Ok(Json(serde_json::json!({
        "id": id,
        "token": token,
        "address": address,
        "outcome": outcome,
    })))
}

#[utoipa::path(get, path = "/ops/addresses/screen", responses((status = 200, description = "Address screening history")), tag = "ops")]
pub async fn list_address_screenings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AddressScreenQuery>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !can_screen_address(&session) {
        return Err(ExchangeError::RoleForbidden);
    }
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let token = query
        .token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let address = query
        .address
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let rows = sqlx::query(
        "SELECT id, token_ticker, address, outcome::text AS outcome, list_name, list_version, at
         FROM address_screenings
         WHERE venue_id = $1
           AND ($2::text IS NULL OR token_ticker = $2)
           AND ($3::text IS NULL OR address = $3 OR lower(address) = lower($3))
         ORDER BY at DESC, id DESC
         LIMIT $4",
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(address)
    .bind(limit)
    .fetch_all(&state.db.postgres)
    .await
    .map_err(raised)?;
    Ok(Json(serde_json::json!({
        "screenings": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "token": row.get::<String, _>("token_ticker"),
            "address": row.get::<String, _>("address"),
            "outcome": row.get::<String, _>("outcome"),
            "list_name": row.get::<String, _>("list_name"),
            "list_version": row.get::<String, _>("list_version"),
            "at": row.get::<DateTime<Utc>, _>("at"),
        })).collect::<Vec<_>>()
    })))
}

#[utoipa::path(get, path = "/ops/markets", responses((status = 200, description = "Markets")), tag = "ops")]
pub async fn list_markets(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !session
        .roles
        .iter()
        .any(|name| name == "market" || name == "legal" || name == "reconciliation")
    {
        return Err(ExchangeError::RoleForbidden);
    }
    let rows = sqlx::query(
        "SELECT m.id, m.status::text AS status, m.investor_scope::text AS scope,
                (SELECT actor_a FROM market_status_events e
                 WHERE e.market_id = m.id AND e.status = 'halt' ORDER BY e.id DESC LIMIT 1) AS halter,
                (SELECT COUNT(*) FROM orders o WHERE o.market_id = m.id AND o.status IN ('pending', 'partially_filled')) AS open_orders
         FROM markets m WHERE m.venue_id = $1 ORDER BY m.id",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    let halted: bool =
        sqlx::query_scalar("SELECT trading_halted FROM venue_controls WHERE venue_id = $1")
            .bind(crate::venue::id())
            .fetch_one(&state.db.postgres)
            .await?;
    Ok(Json(serde_json::json!({
        "trading_halted": halted,
        "markets": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<String, _>("id"),
            "status": row.get::<String, _>("status"),
            "investor_scope": row.get::<String, _>("scope"),
            "halted_by": row.get::<Option<Uuid>, _>("halter"),
            "open_orders": row.get::<i64, _>("open_orders"),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MarketStatusRequest {
    pub market_id: String,
    pub status: String,
    pub reason: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/markets/status", request_body = MarketStatusRequest, responses((status = 200, description = "Market status")), tag = "ops")]
pub async fn market_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MarketStatusRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let db = state.db.clone();
    let current: String = sqlx::query_scalar("SELECT status::text FROM markets WHERE id = $1")
        .bind(&request.market_id)
        .fetch_optional(&db.postgres)
        .await?
        .ok_or(ExchangeError::InvalidParameter {
            message: "market".into(),
        })?;
    let needs_pair = matches!(
        (current.as_str(), request.status.as_str()),
        ("trading" | "halt", "withdraw_only")
            | ("withdraw_only", "delisted")
            | ("pending_notice", "trading")
    );
    if needs_pair {
        let payload = serde_json::json!({
            "market_id": request.market_id,
            "status": request.status,
            "reason": request.reason,
        });
        let target = format!("{}:{}", request.market_id, request.status);
        ops::dual::run(
            &db,
            &session,
            "market_status",
            &target,
            "market",
            "market",
            &payload,
            request.reason.trim().to_string(),
            |pair, db| async move {
                sqlx::query("SELECT apply_market_status($1, $2::market_status, $3, $4, $5)")
                    .bind(&request.market_id)
                    .bind(&request.status)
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
    } else {
        sqlx::query("SELECT apply_market_status($1, $2::market_status, $3, $4, $5)")
            .bind(&request.market_id)
            .bind(&request.status)
            .bind(session.staff_id)
            .bind(None::<Uuid>)
            .bind(&request.reason)
            .execute(&db.postgres)
            .await
            .map_err(raised)?;
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CancelRequest {
    pub market_id: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/markets/cancel-open", request_body = CancelRequest, responses((status = 200, description = "Open orders cancelled")), tag = "ops")]
pub async fn cancel_open(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CancelRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let db = state.db.clone();
    let engine_tx = state.engine_tx.clone();
    let gate = sqlx::query(
        "SELECT m.status::text AS status, c.trading_halted
         FROM markets m JOIN venue_controls c ON c.venue_id = m.venue_id
         WHERE m.id = $1",
    )
    .bind(&request.market_id)
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::InvalidParameter {
        message: "market not found".into(),
    })?;
    let status: String = gate.try_get("status")?;
    let halted: bool = gate.try_get("trading_halted")?;
    if status != "halt" && !halted {
        return Err(ExchangeError::MarketNotHalted);
    }
    let payload = serde_json::json!({ "market_id": request.market_id });
    let result = ops::dual::run(
        &db,
        &session,
        "cancel_open",
        &request.market_id.clone(),
        "market",
        "market",
        &payload,
        "",
        |pair, db| async move {
            ops::cancel_open_orders(
                &db,
                &request.market_id.clone(),
                pair.actor_a,
                pair.actor_b,
                Some(&engine_tx),
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({
        "cancelled": result.cancelled,
        "already_terminal": result.already_terminal,
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BookHaltRequest {
    pub customer_impact: bool,
    pub reason: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/book/halt", request_body = BookHaltRequest, responses((status = 200, description = "Book halted")), tag = "ops")]
pub async fn book_halt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<BookHaltRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "customer_impact": request.customer_impact,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "book_halt",
        crate::venue::id(),
        "market",
        "market",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            sqlx::query_scalar("SELECT book_halt($1, $2, $3, $4, $5)")
                .bind(crate::venue::id())
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(request.customer_impact)
                .bind(&request.reason)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "incident_id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BookResumeRequest {
    #[serde(default)]
    pub actor_recon: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/book/resume", request_body = BookResumeRequest, responses((status = 200, description = "Book flag cleared")), tag = "ops")]
pub async fn book_resume(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<BookResumeRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let _ = request.actor_recon;
    let payload = serde_json::json!({ "venue": crate::venue::id() });
    ops::dual::run(
        &db,
        &session,
        "book_resume",
        crate::venue::id(),
        "market",
        "reconciliation",
        &payload,
        "",
        |pair, db| async move {
            sqlx::query("SELECT book_resume($1, $2, $3)")
                .bind(crate::venue::id())
                .bind(pair.actor_a)
                .bind(pair.actor_b)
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
pub struct HaltClearRequest {
    pub token: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/halts/clear", request_body = HaltClearRequest, responses((status = 200, description = "Halt cleared")), tag = "ops")]
pub async fn halt_clear(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<HaltClearRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "token": request.token });
    ops::dual::run(
        &db,
        &session,
        "halt_clear",
        &request.token.clone(),
        "reconciliation",
        "reconciliation",
        &payload,
        "",
        |pair, db| async move {
            crate::custody::policy::halt_clear(&db, &request.token, pair.actor_a, pair.actor_b)
                .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[utoipa::path(get, path = "/ops/fees", responses((status = 200, description = "Fee proposals")), tag = "ops")]
pub async fn list_fees(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "market").await?;
    let rows = sqlx::query(
        "SELECT id, market_id, maker_fee_bps, taker_fee_bps, vat_bps, announced_at, effective_at, proposer_id, approver_id, fee_schedule_id
         FROM fee_proposals WHERE venue_id = $1 ORDER BY created_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    let schedules = sqlx::query(
        "SELECT id, market_id, maker_fee_bps, taker_fee_bps, vat_bps, announced_at, effective_at, opening
         FROM fee_schedules WHERE venue_id = $1 ORDER BY effective_at DESC, announced_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "proposals": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "market_id": row.get::<Option<String>, _>("market_id"),
            "maker_fee_bps": row.get::<i32, _>("maker_fee_bps"),
            "taker_fee_bps": row.get::<i32, _>("taker_fee_bps"),
            "vat_bps": row.get::<i32, _>("vat_bps"),
            "announced_at": row.get::<DateTime<Utc>, _>("announced_at"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            "proposer_id": row.get::<Uuid, _>("proposer_id"),
            "approver_id": row.get::<Option<Uuid>, _>("approver_id"),
            "fee_schedule_id": row.get::<Option<Uuid>, _>("fee_schedule_id"),
        })).collect::<Vec<_>>(),
        "schedules": schedules.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "market_id": row.get::<Option<String>, _>("market_id"),
            "maker_fee_bps": row.get::<i32, _>("maker_fee_bps"),
            "taker_fee_bps": row.get::<i32, _>("taker_fee_bps"),
            "vat_bps": row.get::<i32, _>("vat_bps"),
            "announced_at": row.get::<DateTime<Utc>, _>("announced_at"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
            "opening": row.get::<bool, _>("opening"),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct FeeProposeRequest {
    pub market_id: Option<String>,
    pub maker_fee_bps: i32,
    pub taker_fee_bps: i32,
    pub vat_bps: i32,
    pub announced_at: String,
    pub effective_at: String,
}

#[utoipa::path(post, path = "/ops/fees/propose", request_body = FeeProposeRequest, responses((status = 200, description = "Proposal stored")), tag = "ops")]
pub async fn fee_propose(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<FeeProposeRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let id: Uuid =
        sqlx::query_scalar("SELECT fee_schedule_propose($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(crate::venue::id())
            .bind(&request.market_id)
            .bind(request.maker_fee_bps)
            .bind(request.taker_fee_bps)
            .bind(request.vat_bps)
            .bind(stamp(&request.announced_at)?)
            .bind(stamp(&request.effective_at)?)
            .bind(session.staff_id)
            .fetch_one(&state.db.postgres)
            .await
            .map_err(raised)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[utoipa::path(post, path = "/ops/fees/approve", request_body = IdRequest, responses((status = 200, description = "Schedule published")), tag = "ops")]
pub async fn fee_approve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<IdRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let id: Uuid = sqlx::query_scalar("SELECT fee_schedule_approve($1, $2)")
        .bind(request.id)
        .bind(session.staff_id)
        .fetch_one(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "fee_schedule_id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SweepRequest {
    pub kind: String,
    pub amount: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/sweeps", request_body = SweepRequest, responses((status = 200, description = "Sweep requested")), tag = "ops")]
pub async fn sweep(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SweepRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    let db = state.db.clone();
    let amount: u128 = request
        .amount
        .parse()
        .map_err(|_| ExchangeError::InvalidAmount)?;
    let payload = serde_json::json!({ "kind": request.kind, "amount": request.amount });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "sweep",
        &format!("{}:{}", request.kind, request.amount),
        "reconciliation",
        "reconciliation",
        &payload,
        "",
        |pair, db| async move {
            ops::request_sweep(
                &db,
                &request.kind.clone(),
                amount,
                pair.actor_a,
                pair.actor_b,
            )
            .await
        },
    )
    .await?;
    let status: String = sqlx::query_scalar("SELECT status FROM sweep_requests WHERE id = $1")
        .bind(id)
        .fetch_one(&db.postgres)
        .await?;
    Ok(Json(serde_json::json!({ "id": id, "status": status })))
}

#[utoipa::path(get, path = "/ops/sweeps", responses((status = 200, description = "Sweep requests")), tag = "ops")]
pub async fn list_sweeps(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "reconciliation").await?;
    let rows = sqlx::query(
        "SELECT id, kind, amount::text AS amount, reference, status, tx_id FROM sweep_requests WHERE venue_id = $1 ORDER BY created_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "sweeps": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "kind": row.get::<String, _>("kind"),
            "amount": row.get::<String, _>("amount"),
            "reference": row.get::<String, _>("reference"),
            "status": row.get::<String, _>("status"),
            "tx_id": row.get::<Option<Uuid>, _>("tx_id"),
        })).collect::<Vec<_>>()
    })))
}

#[utoipa::path(
    get,
    path = "/ops/surveillance",
    params(super::ops_crud::ListQuery),
    responses((status = 200, description = "Alerts")),
    tag = "ops"
)]
pub async fn list_alerts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<super::ops_crud::ListQuery>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "compliance").await?;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let from = match query.from.as_deref() {
        None | Some("") => None,
        Some(value) => Some(
            DateTime::parse_from_rfc3339(value)
                .map(|at| at.with_timezone(&Utc))
                .map_err(|_| ExchangeError::InvalidParameter {
                    message: "timestamp must be RFC 3339".into(),
                })?,
        ),
    };
    let to = match query.to.as_deref() {
        None | Some("") => None,
        Some(value) => Some(
            DateTime::parse_from_rfc3339(value)
                .map(|at| at.with_timezone(&Utc))
                .map_err(|_| ExchangeError::InvalidParameter {
                    message: "timestamp must be RFC 3339".into(),
                })?,
        ),
    };
    let rows = sqlx::query(
        "SELECT a.id, a.rule, a.window_start, a.created_at,
                EXISTS (SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id) AS closed
         FROM surveillance_alerts a
         WHERE a.venue_id = $1
           AND ($2::text IS NULL OR a.rule = $2)
           AND ($3::bool IS NULL OR ($3 = TRUE AND NOT EXISTS (
                    SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id))
                OR ($3 = FALSE AND EXISTS (
                    SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id)))
           AND ($4::uuid IS NULL OR a.id < $4)
           AND ($5::timestamptz IS NULL OR a.created_at >= $5)
           AND ($6::timestamptz IS NULL OR a.created_at <= $6)
         ORDER BY a.created_at DESC, a.id DESC
         LIMIT $7",
    )
    .bind(crate::venue::id())
    .bind(query.rule.as_deref())
    .bind(query.open)
    .bind(
        query
            .cursor
            .as_ref()
            .and_then(|value| Uuid::parse_str(value).ok()),
    )
    .bind(from)
    .bind(to)
    .bind(limit)
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "alerts": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "rule": row.get::<String, _>("rule"),
            "window_start": row.get::<DateTime<Utc>, _>("window_start"),
            "created_at": row.get::<DateTime<Utc>, _>("created_at"),
            "closed": row.get::<bool, _>("closed"),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DispositionRequest {
    pub alert_id: Uuid,
    pub outcome: String,
    pub note: String,
}

#[utoipa::path(post, path = "/ops/surveillance/disposition", request_body = DispositionRequest, responses((status = 200, description = "Disposition stored")), tag = "ops")]
pub async fn dispose_alert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<DispositionRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "compliance").await?;
    ops::dispose_alert(
        &state.db,
        request.alert_id,
        &request.outcome.clone(),
        &request.note.clone(),
        session.staff_id,
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CloseOnlyRequest {
    pub account_id: Uuid,
    pub enabled: bool,
}

#[utoipa::path(post, path = "/ops/accounts/close-only", request_body = CloseOnlyRequest, responses((status = 200, description = "Flag set")), tag = "ops")]
pub async fn close_only(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CloseOnlyRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "compliance").await?;
    sqlx::query("SELECT set_close_only($1, $2, $3)")
        .bind(request.account_id)
        .bind(session.staff_id)
        .bind(request.enabled)
        .execute(&state.db.postgres)
        .await
        .map_err(raised)?;
    state.db.forget_account_sessions(request.account_id).await;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[utoipa::path(get, path = "/ops/complaints", responses((status = 200, description = "Complaints")), tag = "ops")]
pub async fn list_complaints(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "support").await?;
    let rows = sqlx::query(
        "SELECT c.id, c.code, c.subject, c.body, c.opened_at,
                (SELECT kind FROM complaint_events e WHERE e.complaint_id = c.id ORDER BY id DESC LIMIT 1) AS kind
         FROM complaints c WHERE c.venue_id = $1 ORDER BY c.opened_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "complaints": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "code": row.get::<String, _>("code"),
            "subject": row.get::<String, _>("subject"),
            "body": row.get::<String, _>("body"),
            "opened_at": row.get::<DateTime<Utc>, _>("opened_at"),
            "state": row.get::<Option<String>, _>("kind").unwrap_or_else(|| "open".into()),
        })).collect::<Vec<_>>()
    })))
}

#[utoipa::path(post, path = "/ops/complaints/assign", request_body = IdRequest, responses((status = 200, description = "Assigned")), tag = "ops")]
pub async fn assign_complaint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<IdRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "support").await?;
    sqlx::query("SELECT complaint_assign($1, $2)")
        .bind(request.id)
        .bind(session.staff_id)
        .execute(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ResolveRequest {
    pub id: Uuid,
    pub outcome: String,
    pub result: String,
}

#[utoipa::path(post, path = "/ops/complaints/resolve", request_body = ResolveRequest, responses((status = 200, description = "Resolved")), tag = "ops")]
pub async fn resolve_complaint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ResolveRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "support").await?;
    sqlx::query("SELECT complaint_resolve($1, $2, $3, $4)")
        .bind(request.id)
        .bind(session.staff_id)
        .bind(&request.outcome)
        .bind(&request.result)
        .execute(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ProcedureRequest {
    pub code: String,
    pub status: String,
    pub mof_opinion_ref: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/procedures", request_body = ProcedureRequest, responses((status = 200, description = "Version stored")), tag = "ops")]
pub async fn insert_procedure(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ProcedureRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    let body = ops::read_procedure(&request.code)?;
    let payload = serde_json::json!({
        "code": request.code,
        "status": request.status,
        "mof_opinion_ref": request.mof_opinion_ref,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "procedure",
        &format!("{}:{}", request.code, request.status),
        "legal",
        "legal",
        &payload,
        "",
        |pair, db| async move {
            sqlx::query_scalar("SELECT procedure_insert($1, $2, $3, $4, $5, $6, $7)")
                .bind(crate::venue::id())
                .bind(&request.code)
                .bind(ops::sha256(&body).as_slice())
                .bind(&request.status)
                .bind(request.mof_opinion_ref.clone().unwrap_or_default())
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

#[utoipa::path(get, path = "/ops/procedures", responses((status = 200, description = "Procedure versions")), tag = "ops")]
pub async fn list_procedures(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "legal").await?;
    let rows = sqlx::query(
        "SELECT DISTINCT ON (code) code, status, mof_opinion_ref, created_at
         FROM procedure_versions WHERE venue_id = $1 ORDER BY code, created_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "procedures": rows.iter().map(|row| serde_json::json!({
            "code": row.get::<String, _>("code"),
            "status": row.get::<String, _>("status"),
            "mof_opinion_ref": row.get::<Option<String>, _>("mof_opinion_ref"),
            "created_at": row.get::<DateTime<Utc>, _>("created_at"),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DisclosureRequest {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub listing_notice_id: Option<Uuid>,
    pub incident_id: Option<Uuid>,
    pub period: Option<String>,
    pub signed_at: Option<String>,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/disclosures", request_body = DisclosureRequest, responses((status = 200, description = "Published")), tag = "ops")]
pub async fn publish_disclosure(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<DisclosureRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let signed = match &request.signed_at {
        Some(value) => Some(stamp(value)?),
        None => None,
    };
    let needs_pair = matches!(request.kind.as_str(), "listing" | "incident" | "abnormal");
    let id: Uuid = if needs_pair {
        let (role, peer) = if request.kind == "listing" {
            ("market", "market")
        } else {
            ("legal", "market")
        };
        let payload = serde_json::json!({
            "kind": request.kind,
            "title": request.title,
            "body": request.body,
            "listing_notice_id": request.listing_notice_id,
            "incident_id": request.incident_id,
            "period": request.period,
            "signed_at": request.signed_at,
        });
        let target = format!(
            "{}:{}:{}",
            request.kind,
            request.listing_notice_id.unwrap_or_default(),
            request.incident_id.unwrap_or_default()
        );
        ops::dual::run(
            &db,
            &session,
            "disclosure",
            &target,
            role,
            peer,
            &payload,
            "",
            |pair, db| async move {
                sqlx::query_scalar(
                    "SELECT disclosure_publish($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
                )
                .bind(crate::venue::id())
                .bind(&request.kind)
                .bind(&request.title)
                .bind(&request.body)
                .bind(ops::sha256(request.body.as_bytes()).as_slice())
                .bind(request.listing_notice_id)
                .bind(request.incident_id)
                .bind(&request.period)
                .bind(signed)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
            },
        )
        .await?
    } else {
        ops::require_role(&session, "legal")?;
        sqlx::query_scalar(
            "SELECT disclosure_publish($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(crate::venue::id())
        .bind(&request.kind)
        .bind(&request.title)
        .bind(&request.body)
        .bind(ops::sha256(request.body.as_bytes()).as_slice())
        .bind(request.listing_notice_id)
        .bind(request.incident_id)
        .bind(&request.period)
        .bind(signed)
        .bind(session.staff_id)
        .bind(None::<Uuid>)
        .fetch_one(&db.postgres)
        .await
        .map_err(raised)?
    };
    Ok(Json(serde_json::json!({ "id": id })))
}

#[utoipa::path(get, path = "/ops/disclosures", responses((status = 200, description = "Disclosures")), tag = "ops")]
pub async fn list_disclosures(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !session
        .roles
        .iter()
        .any(|role| role == "legal" || role == "market")
    {
        return Err(ExchangeError::RoleForbidden);
    }
    let rows = sqlx::query(
        "SELECT id, kind, title, published_at, incident_id FROM disclosures WHERE venue_id = $1 ORDER BY created_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "disclosures": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "kind": row.get::<String, _>("kind"),
            "title": row.get::<Option<String>, _>("title"),
            "published_at": row.get::<Option<DateTime<Utc>>, _>("published_at"),
            "incident_id": row.get::<Option<Uuid>, _>("incident_id"),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct IncidentRequest {
    pub market_id: Option<String>,
    pub level: String,
    pub customer_impact: bool,
    pub reason: String,
    #[serde(default)]
    pub drill: bool,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/incidents", request_body = IncidentRequest, responses((status = 200, description = "Incident opened")), tag = "ops")]
pub async fn open_incident(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<IncidentRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = if request.drill {
        role(&state, &headers, "legal").await?
    } else {
        role(&state, &headers, "market").await?
    };
    let db = state.db.clone();
    let id: Uuid = if request.drill {
        let payload = serde_json::json!({
            "market_id": request.market_id,
            "level": request.level,
            "customer_impact": request.customer_impact,
            "reason": request.reason,
            "drill": true,
        });
        let target = request.market_id.clone().unwrap_or_else(|| "book".into());
        ops::dual::run(
            &db,
            &session,
            "incident_drill",
            &target,
            "legal",
            "legal",
            &payload,
            request.reason.trim().to_string(),
            |pair, db| async move {
                sqlx::query_scalar("SELECT incident_open($1, $2, $3, $4, $5, $6, $7, $8)")
                    .bind(crate::venue::id())
                    .bind(&request.market_id)
                    .bind(&request.level)
                    .bind(request.customer_impact)
                    .bind(&request.reason)
                    .bind(pair.actor_a)
                    .bind(true)
                    .bind(pair.actor_b)
                    .fetch_one(&db.postgres)
                    .await
                    .map_err(raised)
            },
        )
        .await?
    } else {
        sqlx::query_scalar("SELECT incident_open($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(crate::venue::id())
            .bind(&request.market_id)
            .bind(&request.level)
            .bind(request.customer_impact)
            .bind(&request.reason)
            .bind(session.staff_id)
            .bind(false)
            .bind(None::<Uuid>)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)?
    };
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct IncidentNoteRequest {
    pub id: Uuid,
    pub kind: String,
    pub note: String,
}

#[utoipa::path(post, path = "/ops/incidents/note", request_body = IncidentNoteRequest, responses((status = 200, description = "Note stored")), tag = "ops")]
pub async fn incident_note(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<IncidentNoteRequest>,
) -> Result<Json<serde_json::Value>> {
    let name = if request.kind == "below_threshold" {
        "legal"
    } else {
        "market"
    };
    let session = role(&state, &headers, name).await?;
    sqlx::query("SELECT incident_note($1, $2, $3, $4)")
        .bind(request.id)
        .bind(&request.kind)
        .bind(&request.note)
        .bind(session.staff_id)
        .execute(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[utoipa::path(get, path = "/ops/incidents", responses((status = 200, description = "Incidents")), tag = "ops")]
pub async fn list_incidents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    if !session
        .roles
        .iter()
        .any(|role| role == "market" || role == "legal")
    {
        return Err(ExchangeError::RoleForbidden);
    }
    let rows = sqlx::query(
        "SELECT id, level, customer_impact, reason, opened_at, market_id FROM incidents WHERE venue_id = $1 ORDER BY opened_at DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "incidents": rows.iter().map(|row| serde_json::json!({
            "id": row.get::<Uuid, _>("id"),
            "level": row.get::<String, _>("level"),
            "customer_impact": row.get::<bool, _>("customer_impact"),
            "reason": row.get::<String, _>("reason"),
            "opened_at": row.get::<DateTime<Utc>, _>("opened_at"),
            "market_id": row.get::<Option<String>, _>("market_id"),
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MonthlyRequest {
    pub month: String,
    pub out: String,
}

#[utoipa::path(post, path = "/ops/reports/monthly", request_body = MonthlyRequest, responses((status = 200, description = "Report written")), tag = "ops")]
pub async fn monthly_report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<MonthlyRequest>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "legal").await?;
    let body = ops::regulatory_report(
        &state.db,
        &request.month.clone(),
        std::path::Path::new(&request.out),
    )
    .await?;
    Ok(Json(body))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RetentionRequest {
    pub from: String,
    pub to: String,
    pub out: String,
}

#[utoipa::path(post, path = "/ops/exports/retention", request_body = RetentionRequest, responses((status = 200, description = "Retention written")), tag = "ops")]
pub async fn retention_export(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RetentionRequest>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "legal").await?;
    let manifest = ops::retention_export(
        &state.db,
        stamp(&request.from)?,
        stamp(&request.to)?,
        std::path::Path::new(&request.out),
    )
    .await?;
    Ok(Json(manifest))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct OutRequest {
    pub out: String,
}

#[utoipa::path(post, path = "/ops/exports/licensing", request_body = OutRequest, responses((status = 200, description = "Pack written")), tag = "ops")]
pub async fn licensing_export(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<OutRequest>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "legal").await?;
    ops::licensing_pack(&state.db, std::path::Path::new(&request.out)).await?;
    let assessment_ref: Option<String> = sqlx::query_scalar(
        "SELECT assessment_ref FROM operating_authorizations WHERE venue_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(crate::venue::id())
    .fetch_optional(&state.db.postgres)
    .await?;
    Ok(Json(
        serde_json::json!({ "ok": true, "assessment_ref": assessment_ref }),
    ))
}

#[utoipa::path(get, path = "/ops/staff", responses((status = 200, description = "Staff")), tag = "ops")]
pub async fn list_staff(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let legal = session.roles.iter().any(|name| name == "legal");
    let rows = sqlx::query(
        "SELECT id, display_name, signing_address, disabled_at, is_system FROM staff_members WHERE venue_id = $1 ORDER BY created_at",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    let mut staff = Vec::new();
    for row in rows {
        let id: Uuid = row.get("id");
        let roles = ops::role_names(&state.db, id).await?;
        let mut item = serde_json::json!({
            "id": id,
            "display_name": row.get::<String, _>("display_name"),
            "disabled_at": row.get::<Option<DateTime<Utc>>, _>("disabled_at"),
            "is_system": row.get::<bool, _>("is_system"),
            "roles": roles,
        });
        if legal {
            item["signing_address"] =
                serde_json::json!(row.get::<Option<String>, _>("signing_address"));
        }
        staff.push(item);
    }
    Ok(Json(serde_json::json!({ "staff": staff })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StaffRequest {
    pub display_name: String,
    pub signing_address: String,
}

#[utoipa::path(post, path = "/ops/staff", request_body = StaffRequest, responses((status = 200, description = "Staff created")), tag = "ops")]
pub async fn create_staff(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<StaffRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let id: Uuid = sqlx::query_scalar("SELECT staff_create($1, $2, $3, $4)")
        .bind(crate::venue::id())
        .bind(&request.display_name)
        .bind(&request.signing_address)
        .bind(session.staff_id)
        .fetch_one(&state.db.postgres)
        .await
        .map_err(raised)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RoleRequest {
    pub staff_id: Uuid,
    pub role: String,
    pub action: String,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[utoipa::path(post, path = "/ops/staff/roles", request_body = RoleRequest, responses((status = 200, description = "Role event stored")), tag = "ops")]
pub async fn grant_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RoleRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "legal").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "staff_id": request.staff_id,
        "role": request.role,
        "action": request.action,
    });
    let target = format!("{}:{}:{}", request.staff_id, request.role, request.action);
    ops::dual::run(
        &db,
        &session,
        "staff_role",
        &target,
        "legal",
        "legal",
        &payload,
        "",
        |pair, db| async move {
            sqlx::query("SELECT staff_grant_role($1, $2::staff_role, $3, $4, $5)")
                .bind(request.staff_id)
                .bind(&request.role)
                .bind(&request.action)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .execute(&db.postgres)
                .await
                .map_err(raised)?;
            Ok(())
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[utoipa::path(get, path = "/ops/reconciliation", responses((status = 200, description = "Latest reconciliation")), tag = "ops")]
pub async fn reconciliation(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "reconciliation").await?;
    let rows = sqlx::query(
        "SELECT DISTINCT ON (r.token_ticker) r.token_ticker, r.chain_or_bank_balance::text AS chain,
                r.custody_or_bank_net::text AS book, r.claim_gap::text AS gap, r.clean, r.at,
                c.withdrawals_enabled
         FROM reconciliations r
         LEFT JOIN asset_controls c ON c.venue_id = r.venue_id AND c.token_ticker = r.token_ticker
         WHERE r.venue_id = $1
         ORDER BY r.token_ticker, r.id DESC",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "rows": rows.iter().map(|row| serde_json::json!({
            "token": row.get::<String, _>("token_ticker"),
            "chain_or_bank": row.get::<String, _>("chain"),
            "book": row.get::<String, _>("book"),
            "gap": row.get::<String, _>("gap"),
            "clean": row.get::<bool, _>("clean"),
            "at": row.get::<DateTime<Utc>, _>("at"),
            "withdrawals_enabled": row.get::<Option<bool>, _>("withdrawals_enabled"),
        })).collect::<Vec<_>>()
    })))
}

fn unmatched_json(row: &crate::fiat::unmatched::UnmatchedLine) -> serde_json::Value {
    serde_json::json!({
        "id": row.id,
        "bank_ref": row.bank_ref,
        "amount": row.amount,
        "narrative": row.narrative,
        "status": row.status,
        "imported_at": row.imported_at,
        "last4": row.last4,
        "counterparty_name": row.counterparty_name,
        "suggested_account_id": row.suggested_account_id,
        "can_rematch": row.can_rematch,
        "can_refund": row.can_refund,
        "block_reason": row.block_reason,
    })
}

async fn unmatched_reader(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<crate::ops::StaffSession> {
    let session = bearer(state, headers).await?;
    if session
        .roles
        .iter()
        .any(|role| role == "reconciliation" || role == "support")
    {
        Ok(session)
    } else {
        Err(ExchangeError::RoleForbidden)
    }
}

#[utoipa::path(get, path = "/ops/fiat/unmatched", responses((status = 200, description = "Unmatched VND deposits")), tag = "ops")]
pub async fn list_unmatched(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    unmatched_reader(&state, &headers).await?;
    if !crate::venue::is_vn() {
        return Ok(Json(serde_json::json!({ "lines": [] })));
    }
    let keys = crate::kyc::keys()?;
    let lines = crate::fiat::unmatched::list(&state.db, &keys).await?;
    Ok(Json(serde_json::json!({
        "lines": lines.iter().map(unmatched_json).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UnmatchedActionRequest {
    pub statement_line_id: Uuid,
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub reason: String,
}

#[utoipa::path(post, path = "/ops/fiat/unmatched/rematch", request_body = UnmatchedActionRequest, responses((status = 200, description = "Unmatched deposit credited")), tag = "ops")]
pub async fn rematch_unmatched(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<UnmatchedActionRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "statement_line_id": request.statement_line_id,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "fiat_unmatched_rematch",
        &request.statement_line_id.to_string(),
        "reconciliation",
        "reconciliation",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            crate::fiat::unmatched::rematch(
                &db,
                request.statement_line_id,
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

#[utoipa::path(post, path = "/ops/fiat/unmatched/refund", request_body = UnmatchedActionRequest, responses((status = 200, description = "Unmatched deposit return requested")), tag = "ops")]
pub async fn refund_unmatched(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<UnmatchedActionRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    let db = state.db.clone();
    let keys = crate::kyc::keys()?;
    let payload = serde_json::json!({
        "statement_line_id": request.statement_line_id,
        "reason": request.reason,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "fiat_unmatched_refund",
        &request.statement_line_id.to_string(),
        "reconciliation",
        "reconciliation",
        &payload,
        request.reason.trim().to_string(),
        |pair, db| async move {
            crate::fiat::unmatched::refund(
                &db,
                &keys,
                request.statement_line_id,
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

#[utoipa::path(get, path = "/ops/today", responses((status = 200, description = "Work counts")), tag = "ops")]
pub async fn today(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let mut body = serde_json::Map::new();
    if session.roles.iter().any(|role| role == "kyc") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM accounts WHERE venue_id = $1 AND status = 'in_review'",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("kyc".into(), serde_json::json!(n));
    }
    if session.roles.iter().any(|role| role == "withdrawals") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM withdrawal_requests WHERE venue_id = $1 AND status::text IN ('requested', 'approved')",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("withdrawals".into(), serde_json::json!(n));
    }
    if session.roles.iter().any(|role| role == "compliance") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM surveillance_alerts a WHERE venue_id = $1 AND NOT EXISTS (
                SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id)",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("alerts".into(), serde_json::json!(n));
    }
    if session.roles.iter().any(|role| role == "support") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM complaints c WHERE venue_id = $1 AND NOT EXISTS (
                SELECT 1 FROM complaint_events e WHERE e.complaint_id = c.id AND e.kind = 'resolved')",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("complaints".into(), serde_json::json!(n));
    }
    if session.roles.iter().any(|role| role == "market") {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM markets WHERE venue_id = $1 AND status::text IN ('halt', 'post_only')",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("markets".into(), serde_json::json!(n));
    }
    if session.roles.iter().any(|role| role == "reconciliation") {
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
        let halted: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM asset_controls WHERE venue_id = $1 AND withdrawals_enabled = FALSE",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        let unmatched: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM bank_statement_lines l
             JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
             WHERE v.venue_id = $1 AND v.purpose = 'client' AND l.amount > 0
               AND l.status IN ('unmatched', 'returning')",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert(
            "reconciliation".into(),
            serde_json::json!(halted + i64::from(dirty) + unmatched),
        );
    }
    if session
        .roles
        .iter()
        .any(|role| role == "legal" || role == "market")
    {
        let n: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM incidents
             WHERE venue_id = $1 AND customer_impact = TRUE
               AND NOT EXISTS (
                   SELECT 1 FROM disclosures d
                   WHERE d.incident_id = incidents.id AND d.published_at IS NOT NULL)",
        )
        .bind(crate::venue::id())
        .fetch_one(&state.db.postgres)
        .await?;
        body.insert("incidents".into(), serde_json::json!(n));
    }
    if session.roles.iter().any(|role| role == "legal") {
        let status = ops::pilot_status(&state.db).await?;
        let n = status["missing"]
            .as_array()
            .map(|rows| rows.len())
            .unwrap_or(0);
        body.insert("pilot".into(), serde_json::json!(n as i64));
    }
    Ok(Json(serde_json::Value::Object(body)))
}

#[utoipa::path(get, path = "/ops/engineering", params(super::ops_crud::ListQuery), responses((status = 200, description = "Technical log")), tag = "ops")]
pub async fn engineering(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<super::ops_crud::ListQuery>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "engineering").await?;
    let from = match query.from.as_deref() {
        None | Some("") => None,
        Some(value) => Some(
            DateTime::parse_from_rfc3339(value)
                .map_err(|_| ExchangeError::InvalidParameter {
                    message: "from must be RFC3339".into(),
                })?
                .with_timezone(&Utc),
        ),
    };
    let to = match query.to.as_deref() {
        None | Some("") => None,
        Some(value) => Some(
            DateTime::parse_from_rfc3339(value)
                .map_err(|_| ExchangeError::InvalidParameter {
                    message: "to must be RFC3339".into(),
                })?
                .with_timezone(&Utc),
        ),
    };
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = sqlx::query(
        "SELECT id, action, at FROM audit_log
         WHERE actor_staff_id IS NOT NULL
           AND ($1::text IS NULL OR action = $1)
           AND ($2::timestamptz IS NULL OR at >= $2)
           AND ($3::timestamptz IS NULL OR at <= $3)
           AND ($4::bigint IS NULL OR id < $4)
         ORDER BY id DESC LIMIT $5",
    )
    .bind(query.action.as_deref().filter(|value| !value.is_empty()))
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
        })).collect::<Vec<_>>()
    })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ActorPair {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AuthorizationRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub license_ref: String,
    pub license_granted_on: String,
    pub assessment_ref: String,
    pub pentest_ref: String,
    pub log_sink_ref: String,
    pub network_ref: String,
    pub cold_key_ref: String,
    pub bank_attestation_ref: String,
    #[serde(default)]
    pub test_fixture: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DrillRecordRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub kind: String,
    pub outcome: String,
    pub rpo_seconds: Option<i32>,
    pub read_door_seconds: Option<i32>,
    pub retired_address: Option<String>,
    pub replacement_address: Option<String>,
    #[serde(default)]
    pub test_fixture: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct HouseOpenRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub signing_address: String,
    pub legal_name: String,
    pub registration_number: String,
    pub bank_account: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GoLiveRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub market_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DailyCloseRequest {
    pub book_date: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct FilingRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub month: String,
    pub report_id: Uuid,
    pub mof_ref: String,
    pub mps_ref: String,
    pub sbv_ref: String,
    pub as_of: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PoolSweepRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub token: String,
    pub amount: String,
    pub direction: String,
}

#[utoipa::path(get, path = "/ops/pilot", responses((status = 200, description = "Pilot gate")), tag = "ops")]
pub async fn pilot_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let mut allowed = false;
    for name in [
        "legal",
        "market",
        "reconciliation",
        "engineering",
        "compliance",
    ] {
        if role(&state, &headers, name).await.is_ok() {
            allowed = true;
            break;
        }
    }
    if !allowed {
        return Err(ExchangeError::RoleForbidden);
    }
    Ok(Json(ops::pilot_status(&state.db).await?))
}

#[utoipa::path(post, path = "/ops/pilot", request_body = ActorPair, responses((status = 200, description = "Pilot armed")), tag = "ops")]
pub async fn pilot_arm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(_request): Json<ActorPair>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "arm": true });
    Ok(Json(
        ops::dual::run(
            &db,
            &session,
            "pilot_arm",
            crate::venue::id(),
            "legal",
            "reconciliation",
            &payload,
            "",
            |pair, db| async move { ops::pilot_arm(&db, pair.actor_a, pair.actor_b).await },
        )
        .await?,
    ))
}

#[utoipa::path(post, path = "/ops/pilot/authorization", request_body = AuthorizationRequest, responses((status = 200, description = "Authorization stored")), tag = "ops")]
pub async fn pilot_authorization(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AuthorizationRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let granted = chrono::NaiveDate::parse_from_str(&request.license_granted_on, "%Y-%m-%d")
        .map_err(|_| ExchangeError::InvalidParameter {
            message: "date".into(),
        })?;
    let payload = serde_json::json!({
        "license_ref": request.license_ref,
        "license_granted_on": request.license_granted_on,
        "assessment_ref": request.assessment_ref,
        "pentest_ref": request.pentest_ref,
        "log_sink_ref": request.log_sink_ref,
        "network_ref": request.network_ref,
        "cold_key_ref": request.cold_key_ref,
        "bank_attestation_ref": request.bank_attestation_ref,
        "test_fixture": request.test_fixture,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "pilot_authorization",
        crate::venue::id(),
        "legal",
        "engineering",
        &payload,
        "",
        |pair, db| async move {
            ops::authorization_record(
                &db,
                pair.actor_a,
                pair.actor_b,
                &request.license_ref.clone(),
                granted,
                &request.assessment_ref.clone(),
                &request.pentest_ref.clone(),
                &request.log_sink_ref.clone(),
                &request.network_ref.clone(),
                &request.cold_key_ref.clone(),
                &request.bank_attestation_ref.clone(),
                request.test_fixture,
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[utoipa::path(post, path = "/ops/pilot/drill", request_body = DrillRecordRequest, responses((status = 200, description = "Drill stored")), tag = "ops")]
pub async fn pilot_drill(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<DrillRecordRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "kind": request.kind,
        "outcome": request.outcome,
        "rpo_seconds": request.rpo_seconds,
        "read_door_seconds": request.read_door_seconds,
        "retired_address": request.retired_address,
        "replacement_address": request.replacement_address,
        "test_fixture": request.test_fixture,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "pilot_drill",
        &request.kind.clone(),
        "engineering",
        "reconciliation",
        &payload,
        "",
        |pair, db| async move {
            ops::drill_record(
                &db,
                &request.kind.clone(),
                &request.outcome.clone(),
                request.rpo_seconds,
                request.read_door_seconds,
                request.retired_address.as_deref(),
                request.replacement_address.as_deref(),
                request.test_fixture,
                pair.actor_a,
                pair.actor_b,
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[utoipa::path(post, path = "/ops/house", request_body = HouseOpenRequest, responses((status = 200, description = "House opened")), tag = "ops")]
pub async fn house_open(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<HouseOpenRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "signing_address": request.signing_address,
        "legal_name": request.legal_name,
        "registration_number": request.registration_number,
        "bank_account": request.bank_account,
    });
    Ok(Json(
        ops::dual::run(
            &db,
            &session,
            "house_open",
            crate::venue::id(),
            "legal",
            "market",
            &payload,
            "",
            |pair, db| async move {
                ops::house_open(
                    &db,
                    pair.actor_a,
                    pair.actor_b,
                    &request.signing_address.clone(),
                    &request.legal_name.clone(),
                    &request.registration_number.clone(),
                    request.bank_account.as_deref(),
                )
                .await
            },
        )
        .await?,
    ))
}

#[utoipa::path(post, path = "/ops/assets/go-live", request_body = GoLiveRequest, responses((status = 200, description = "Market opened")), tag = "ops")]
pub async fn go_live(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<GoLiveRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "market").await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "market_id": request.market_id });
    ops::dual::run(
        &db,
        &session,
        "go_live",
        &request.market_id.clone(),
        "market",
        "market",
        &payload,
        "",
        |pair, db| async move {
            ops::asset_go_live(&db, &request.market_id, pair.actor_a, pair.actor_b).await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[utoipa::path(post, path = "/ops/daily-close", request_body = DailyCloseRequest, responses((status = 200, description = "Daily close")), tag = "ops")]
pub async fn daily_close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<DailyCloseRequest>,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "reconciliation").await?;
    let date = chrono::NaiveDate::parse_from_str(&request.book_date, "%Y-%m-%d").map_err(|_| {
        ExchangeError::InvalidParameter {
            message: "date".into(),
        }
    })?;
    Ok(Json(serde_json::json!(
        ops::daily_close(&state.db, date).await?
    )))
}

#[utoipa::path(post, path = "/ops/filings", request_body = FilingRequest, responses((status = 200, description = "Filing stored")), tag = "ops")]
pub async fn file_report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<FilingRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let as_of = stamp(&request.as_of)?;
    let payload = serde_json::json!({
        "month": request.month,
        "report_id": request.report_id,
        "mof_ref": request.mof_ref,
        "mps_ref": request.mps_ref,
        "sbv_ref": request.sbv_ref,
        "as_of": request.as_of,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "filing",
        &request.month.clone(),
        "legal",
        "compliance",
        &payload,
        "",
        |pair, db| async move {
            sqlx::query_scalar("SELECT filing_record($1, $2, $3, $4, $5, $6, $7, $8, $9)")
                .bind(crate::venue::id())
                .bind(&request.month)
                .bind(request.report_id)
                .bind(&request.mof_ref)
                .bind(&request.mps_ref)
                .bind(&request.sbv_ref)
                .bind(pair.actor_a)
                .bind(pair.actor_b)
                .bind(as_of)
                .fetch_one(&db.postgres)
                .await
                .map_err(raised)
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[utoipa::path(get, path = "/ops/pool", responses((status = 200, description = "Pool owed")), tag = "ops")]
pub async fn pool_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    role(&state, &headers, "reconciliation").await?;
    let rows = sqlx::query(
        "SELECT token_ticker, owed_to_house::text AS owed FROM pool_positions WHERE venue_id = $1",
    )
    .bind(crate::venue::id())
    .fetch_all(&state.db.postgres)
    .await?;
    Ok(Json(serde_json::json!({
        "positions": rows.iter().map(|row| serde_json::json!({
            "token": row.get::<String, _>("token_ticker"),
            "owed_to_house": row.get::<String, _>("owed"),
        })).collect::<Vec<_>>()
    })))
}

#[utoipa::path(post, path = "/ops/pool", request_body = PoolSweepRequest, responses((status = 200, description = "Pool sweep")), tag = "ops")]
pub async fn pool_sweep(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<PoolSweepRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = role(&state, &headers, "reconciliation").await?;
    let db = state.db.clone();
    let amount: u128 = request
        .amount
        .parse()
        .map_err(|_| ExchangeError::InvalidAmount)?;
    let payload = serde_json::json!({
        "token": request.token,
        "amount": request.amount,
        "direction": request.direction,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "pool_sweep",
        &format!("{}:{}:{}", request.token, request.amount, request.direction),
        "reconciliation",
        "reconciliation",
        &payload,
        "",
        |pair, db| async move {
            ops::pool_sweep(
                &db,
                &request.token.clone(),
                amount,
                &request.direction.clone(),
                pair.actor_a,
                pair.actor_b,
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

fn stamp(value: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|parsed| parsed.with_timezone(&Utc))
        .map_err(|_| ExchangeError::InvalidParameter {
            message: "timestamp".into(),
        })
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SealRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub quote_ticker: Option<String>,
    pub quote_kind: Option<String>,
    pub quote_decimals: Option<i32>,
    pub data_region: Option<String>,
    pub retention_years: Option<i32>,
}

#[utoipa::path(post, path = "/ops/venue/seal", request_body = SealRequest, responses((status = 200, description = "Book sealed")), tag = "ops")]
pub async fn seal_venue(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SealRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let profile = match (
        request.quote_ticker.clone(),
        request.quote_kind.clone(),
        request.quote_decimals,
        request.data_region.clone(),
        request.retention_years,
    ) {
        (None, None, None, None, None) => None,
        (
            Some(quote_ticker),
            Some(quote_kind),
            Some(quote_decimals),
            Some(data_region),
            Some(retention_years),
        ) => Some(ops::SealProfile {
            quote_ticker,
            quote_kind,
            quote_decimals,
            data_region,
            retention_years,
        }),
        _ => {
            return Err(ExchangeError::InvalidParameter {
                message: "profile".into(),
            })
        }
    };
    let payload = serde_json::json!({
        "quote_ticker": request.quote_ticker,
        "quote_kind": request.quote_kind,
        "quote_decimals": request.quote_decimals,
        "data_region": request.data_region,
        "retention_years": request.retention_years,
    });
    Ok(
        Json(
            ops::dual::run(
                &db,
                &session,
                "venue_seal",
                crate::venue::id(),
                "legal",
                "engineering",
                &payload,
                "",
                |pair, db| async move {
                    ops::seal_venue(&db, pair.actor_a, pair.actor_b, profile).await
                },
            )
            .await?,
        ),
    )
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ForeignAuthorizationRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub license_ref: Option<String>,
    pub region_attestation_ref: Option<String>,
    pub cold_key_ref: Option<String>,
    pub pentest_ref: Option<String>,
    pub log_sink_ref: Option<String>,
    pub fiat_rail_ref: Option<String>,
    #[serde(default)]
    pub test_fixture: bool,
}

#[utoipa::path(post, path = "/ops/foreign/authorization", request_body = ForeignAuthorizationRequest, responses((status = 200, description = "Foreign authorization stored")), tag = "ops")]
pub async fn foreign_authorization(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ForeignAuthorizationRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({
        "license_ref": request.license_ref,
        "region_attestation_ref": request.region_attestation_ref,
        "cold_key_ref": request.cold_key_ref,
        "pentest_ref": request.pentest_ref,
        "log_sink_ref": request.log_sink_ref,
        "fiat_rail_ref": request.fiat_rail_ref,
        "test_fixture": request.test_fixture,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "foreign_authorization",
        crate::venue::id(),
        "legal",
        "engineering",
        &payload,
        "",
        |pair, db| async move {
            ops::foreign_authorization(
                &db,
                pair.actor_a,
                pair.actor_b,
                request.license_ref.as_deref(),
                request.region_attestation_ref.as_deref(),
                request.cold_key_ref.as_deref(),
                request.pentest_ref.as_deref(),
                request.log_sink_ref.as_deref(),
                request.fiat_rail_ref.as_deref(),
                request.test_fixture,
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[utoipa::path(post, path = "/ops/foreign/arm", request_body = ActorPair, responses((status = 200, description = "Foreign book armed")), tag = "ops")]
pub async fn foreign_arm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(_request): Json<ActorPair>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let payload = serde_json::json!({ "arm": true });
    Ok(Json(
        ops::dual::run(
            &db,
            &session,
            "foreign_arm",
            crate::venue::id(),
            "legal",
            "engineering",
            &payload,
            "",
            |pair, db| async move { ops::foreign_arm(&db, pair.actor_a, pair.actor_b).await },
        )
        .await?,
    ))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TaxPolicyRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub bps: i32,
    pub effective_at: String,
}

#[utoipa::path(post, path = "/ops/tax/policies", request_body = TaxPolicyRequest, responses((status = 200, description = "Tax policy stored")), tag = "ops")]
pub async fn tax_policy(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<TaxPolicyRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let effective = stamp(&request.effective_at)?;
    let payload = serde_json::json!({ "bps": request.bps, "effective_at": request.effective_at });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "tax_policy",
        &format!("{}:{}", request.bps, request.effective_at),
        "legal",
        "reconciliation",
        &payload,
        "",
        |pair, db| async move {
            ops::tax_policy(&db, pair.actor_a, pair.actor_b, request.bps, effective).await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LiquidityPermitRequest {
    #[serde(default)]
    pub actor_b: Option<Uuid>,
    pub mode: String,
    pub license_clause_ref: String,
    pub effective_at: String,
}

#[utoipa::path(post, path = "/ops/liquidity/permits", request_body = LiquidityPermitRequest, responses((status = 200, description = "Liquidity permit stored")), tag = "ops")]
pub async fn liquidity_permit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<LiquidityPermitRequest>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    let db = state.db.clone();
    let effective = stamp(&request.effective_at)?;
    let payload = serde_json::json!({
        "mode": request.mode,
        "license_clause_ref": request.license_clause_ref,
        "effective_at": request.effective_at,
    });
    let id: Uuid = ops::dual::run(
        &db,
        &session,
        "liquidity_permit",
        &format!("{}:{}", request.mode, request.effective_at),
        "legal",
        "market",
        &payload,
        "",
        |pair, db| async move {
            ops::liquidity_permit(
                &db,
                pair.actor_a,
                pair.actor_b,
                &request.mode.clone(),
                &request.license_clause_ref.clone(),
                effective,
            )
            .await
        },
    )
    .await?;
    Ok(Json(serde_json::json!({ "id": id })))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LocalReportRequest {
    pub month: String,
}

#[utoipa::path(post, path = "/ops/reports/local", request_body = LocalReportRequest, responses((status = 200, description = "Local report stored")), tag = "ops")]
pub async fn local_report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<LocalReportRequest>,
) -> Result<Json<serde_json::Value>> {
    let _session = role(&state, &headers, "legal").await?;
    Ok(Json(ops::local_report(&state.db, &request.month).await?))
}

#[utoipa::path(get, path = "/ops/parameters", responses((status = 200, description = "Parameter rows in force"), (status = 403, description = "Role cannot read parameters")), tag = "ops")]
pub async fn parameters(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    Ok(Json(super::desk::parameters(&state.db, &session).await?))
}

#[utoipa::path(
    get,
    path = "/ops/stats",
    params(("window" = Option<String>, Query, description = "24h, 7d, 30d, or all. Defaults to 30d")),
    responses((status = 200, description = "Book statistics"), (status = 403, description = "Role cannot read statistics")),
    tag = "ops"
)]
pub async fn book_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<super::stats::WindowQuery>,
) -> Result<Json<serde_json::Value>> {
    let session = bearer(&state, &headers).await?;
    Ok(Json(
        super::desk::statistics(&state.db, &session, query.window.as_deref()).await?,
    ))
}

#[derive(utoipa::OpenApi)]
#[openapi(
    info(title = "Exchange operations", version = "0.1.0", description = "Staff portal"),
    paths(
        open_session, close_session, session_profile, kyc_queue, kyc_view, kyc_screen, kyc_decide,
        list_withdrawals, approve_withdrawal, address_screen, list_address_screenings, list_markets, market_status, cancel_open,
        book_halt, book_resume, halt_clear, list_fees, fee_propose, fee_approve, sweep,
        list_sweeps, list_alerts, dispose_alert, close_only, list_complaints, assign_complaint,
        resolve_complaint, insert_procedure, list_procedures, publish_disclosure, list_disclosures,
        open_incident, incident_note, list_incidents, monthly_report, retention_export,
        licensing_export, list_staff, create_staff, grant_role, reconciliation, list_unmatched,
        rematch_unmatched, refund_unmatched, dual_pending, today, engineering,
        pilot_status, pilot_arm, pilot_authorization, pilot_drill, house_open, go_live,
        daily_close, file_report, pool_status, pool_sweep, seal_venue, foreign_authorization,
        foreign_arm, tax_policy, liquidity_permit, local_report, parameters, book_stats,
        crate::api::rest::ops_crud::withdrawal_detail, crate::api::rest::ops_crud::alert_detail,
        crate::api::rest::ops_crud::complaint_detail, crate::api::rest::ops_crud::market_detail,
        crate::api::rest::ops_crud::list_assets, crate::api::rest::ops_crud::asset_policies,
        crate::api::rest::ops_crud::parameters_history, crate::api::rest::ops_crud::account_detail,
        crate::api::rest::ops_crud::staff_roles, crate::api::rest::ops_crud::house_status,
        crate::api::rest::ops_crud::risk_today, crate::api::rest::ops_crud::audit,
        crate::api::rest::ops_crud::staff_disable, crate::api::rest::ops_crud::staff_subject,
        crate::api::rest::ops_crud::insert_surveillance, crate::api::rest::ops_crud::insert_complaints,
        crate::api::rest::ops_crud::insert_tax, crate::api::rest::ops_crud::insert_compliance,
        crate::api::rest::ops_crud::insert_fx_rate,
        crate::api::rest::ops_crud::insert_price_mark,
        crate::api::rest::ops_crud::insert_risk_caps, crate::api::rest::ops_crud::insert_circuit,
        crate::api::rest::ops_crud::insert_market_risk, crate::api::rest::ops_crud::insert_house_limits,
        crate::api::rest::ops_crud::insert_user_bots, crate::api::rest::ops_crud::insert_asset_policy,
        crate::api::rest::ops_crud::create_asset, crate::api::rest::ops_crud::create_market,
        crate::api::rest::ops_crud::insert_market_params, crate::api::rest::ops_crud::insert_account_risk,
        crate::api::rest::ops_crud::list_venue_banks, crate::api::rest::ops_crud::insert_venue_bank,
        crate::api::rest::ops_crud::enable_venue_fiat, crate::api::rest::ops_crud::get_venue_fiat_feed,
        crate::api::rest::ops_crud::insert_venue_fiat_feed, crate::api::rest::ops_crud::asset_custody,
        crate::api::rest::ops_crud::insert_chain_source, crate::api::rest::ops_crud::insert_operating_address,
        crate::api::rest::ops_crud::enable_asset_custody, crate::api::rest::ops_crud::asset_draft,
        crate::api::rest::ops_crud::edit_asset, crate::api::rest::ops_crud::remove_asset,
        crate::api::rest::ops_crud::edit_market, crate::api::rest::ops_crud::remove_market
    ),
    components(schemas(
        SessionRequest, AccountRequest, ScreenRequest, AddressScreenRequest, DecideRequest, IdRequest, MarketStatusRequest,
        CancelRequest, BookHaltRequest, BookResumeRequest, HaltClearRequest, FeeProposeRequest,
        SweepRequest, DispositionRequest, CloseOnlyRequest, ResolveRequest, ProcedureRequest,
        DisclosureRequest, IncidentRequest, IncidentNoteRequest, MonthlyRequest, RetentionRequest,
        OutRequest, StaffRequest, RoleRequest, ActorPair, AuthorizationRequest,
        DrillRecordRequest, HouseOpenRequest, GoLiveRequest, DailyCloseRequest, FilingRequest,
        PoolSweepRequest, SealRequest, ForeignAuthorizationRequest, TaxPolicyRequest,
        LiquidityPermitRequest, LocalReportRequest,
        crate::api::rest::ops_crud::StaffDisableRequest, crate::api::rest::ops_crud::StaffSubjectRequest,
        crate::api::rest::ops_crud::SurveillanceParamRequest, crate::api::rest::ops_crud::ComplaintParamRequest,
        crate::api::rest::ops_crud::TaxParamRequest, crate::api::rest::ops_crud::ComplianceParamRequest,
        crate::api::rest::ops_crud::FxRateRequest,
        crate::api::rest::ops_crud::PriceMarkRequest,
        crate::api::rest::ops_crud::RiskCapRequest, crate::api::rest::ops_crud::CircuitParamRequest,
        crate::api::rest::ops_crud::MarketRiskRequest, crate::api::rest::ops_crud::HouseLimitRequest,
        crate::api::rest::ops_crud::UserBotsRequest, crate::api::rest::ops_crud::AssetPolicyRequest,
        crate::api::rest::ops_crud::AssetCreateRequest, crate::api::rest::ops_crud::MarketCreateRequest,
        crate::api::rest::ops_crud::MarketParamsRequest, crate::api::rest::ops_crud::AccountRiskRequest,
        crate::api::rest::ops_crud::VenueBankRequest, crate::api::rest::ops_crud::VenueFiatEnableRequest,
        crate::api::rest::ops_crud::VenueFiatFeedRequest,
        crate::api::rest::ops_crud::ChainSourceRequest, crate::api::rest::ops_crud::OperatingAddressRequest,
        crate::api::rest::ops_crud::CustodyEnableRequest, crate::api::rest::ops_crud::AssetEditRequest,
        crate::api::rest::ops_crud::AssetRemoveRequest, crate::api::rest::ops_crud::MarketEditRequest,
        crate::api::rest::ops_crud::MarketRemoveRequest
    )),
    tags((name = "ops", description = "Staff operations"))
)]
pub struct OpsApiDoc;
