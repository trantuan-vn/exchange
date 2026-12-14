//! Customer grid and DCA bots. Create and arm take a session. Pause, resume and stop also take a trade key.
//! Backtests take a session or a read key.

use std::net::IpAddr;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::{self, ApiKeyRequest, ApiKeyUse, PeerIp};
use crate::db::bots::{BotEvent, BotRecord};
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::ApiOrder;
use crate::strategy;
use crate::strategy::backtest::{self, BacktestAccepted, BacktestRecord, BacktestResult};

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateBotRequest {
    pub kind: String,
    pub market_id: String,
    pub config: Value,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ArmBotRequest {
    pub risk_ack: bool,
    /// Quote atoms the server computed, as an integer string.
    pub max_quote_locked: String,
}

/// Times are Unix seconds with `from < oos_from < to` and at most 366 days in total.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct BacktestRequest {
    pub kind: String,
    pub market_id: String,
    pub config: Value,
    pub from: i64,
    pub oos_from: i64,
    pub to: i64,
    /// Default 10, at most 100. Zero is treated as 10.
    pub slippage_bps: Option<u32>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct BotView {
    pub id: Uuid,
    pub market_id: String,
    pub kind: String,
    pub status: String,
    pub config: Value,
    pub max_quote_locked: Option<String>,
    pub generation: i32,
    pub base_bought: String,
    pub base_sold: String,
    pub quote_spent: String,
    pub halt_reason: Option<String>,
    pub risk_ack_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct BotEventView {
    pub kind: String,
    pub detail: Value,
    pub at: DateTime<Utc>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct BotList {
    pub bots: Vec<BotView>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct BotDetail {
    pub id: Uuid,
    pub market_id: String,
    pub kind: String,
    pub status: String,
    pub config: Value,
    pub max_quote_locked: Option<String>,
    pub generation: i32,
    pub base_bought: String,
    pub base_sold: String,
    pub quote_spent: String,
    pub halt_reason: Option<String>,
    pub risk_ack_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub latest_event: Option<BotEventView>,
    pub open_orders: Vec<ApiOrder>,
    pub fees_paid: String,
}

fn view(bot: &BotRecord) -> BotView {
    BotView {
        id: bot.id,
        market_id: bot.market_id.clone(),
        kind: bot.kind.clone(),
        status: bot.status.clone(),
        config: bot.config.clone(),
        max_quote_locked: bot.max_quote_locked.map(|value| value.to_string()),
        generation: bot.generation,
        base_bought: bot.base_bought.to_string(),
        base_sold: bot.base_sold.to_string(),
        quote_spent: bot.quote_spent.to_string(),
        halt_reason: bot.halt_reason.clone(),
        risk_ack_at: bot.risk_ack_at,
        created_at: bot.created_at,
        updated_at: bot.updated_at,
    }
}

fn event_view(event: BotEvent) -> BotEventView {
    BotEventView {
        kind: event.kind,
        detail: event.detail,
        at: event.at,
    }
}

fn session_only(headers: &HeaderMap) -> Result<()> {
    if auth::api_key_attempt(headers) {
        return Err(ExchangeError::ApiKeyScope);
    }
    Ok(())
}

async fn control_account(
    state: &crate::AppState,
    headers: &HeaderMap,
    uri: &Uri,
    body: &[u8],
    peer: Option<IpAddr>,
) -> Result<crate::models::domain::Account> {
    if auth::api_key_attempt(headers) {
        auth::authenticate_api_key(
            &state.db,
            &state.api_key_limits,
            ApiKeyRequest {
                headers,
                method: "POST",
                path_and_query: auth::path_and_query(uri),
                body,
                peer,
                use_kind: ApiKeyUse::Trade,
                claimed_account: None,
                command_id: None,
            },
        )
        .await
    } else {
        auth::account_from_bearer(&state.db, headers).await
    }
}

async fn read_account(
    state: &crate::AppState,
    headers: &HeaderMap,
    method: &str,
    uri: &Uri,
    body: &[u8],
    peer: Option<IpAddr>,
) -> Result<crate::models::domain::Account> {
    if auth::api_key_attempt(headers) {
        auth::authenticate_api_key(
            &state.db,
            &state.api_key_limits,
            ApiKeyRequest {
                headers,
                method,
                path_and_query: auth::path_and_query(uri),
                body,
                peer,
                use_kind: ApiKeyUse::Read,
                claimed_account: None,
                command_id: None,
            },
        )
        .await
    } else {
        auth::account_from_bearer(&state.db, headers).await
    }
}

async fn detail(state: &crate::AppState, bot: &BotRecord) -> Result<BotDetail> {
    let summary = view(bot);
    let latest = state.db.latest_bot_event(bot.id).await?;
    let mut open_orders = Vec::new();
    for level in state.db.list_bot_levels(bot.id).await? {
        for (status, order_id) in [
            (level.buy_status.as_str(), level.buy_order_id),
            (level.sell_status.as_str(), level.sell_order_id),
        ] {
            if status != "open" {
                continue;
            }
            if let Some(order_id) = order_id {
                if let Some(order) = state.db.find_order(order_id).await? {
                    if matches!(
                        order.status,
                        crate::models::domain::OrderStatus::Pending
                            | crate::models::domain::OrderStatus::PartiallyFilled
                    ) {
                        open_orders.push(ApiOrder::from(order));
                    }
                }
            }
        }
    }
    for slice in state.db.list_bot_slices(bot.id).await? {
        if slice.status != "open" {
            continue;
        }
        if let Some(order_id) = slice.order_id {
            if let Some(order) = state.db.find_order(order_id).await? {
                if matches!(
                    order.status,
                    crate::models::domain::OrderStatus::Pending
                        | crate::models::domain::OrderStatus::PartiallyFilled
                ) {
                    open_orders.push(ApiOrder::from(order));
                }
            }
        }
    }
    let fees = state.db.bot_fees_quote(bot.id).await?;
    Ok(BotDetail {
        id: summary.id,
        market_id: summary.market_id,
        kind: summary.kind,
        status: summary.status,
        config: summary.config,
        max_quote_locked: summary.max_quote_locked,
        generation: summary.generation,
        base_bought: summary.base_bought,
        base_sold: summary.base_sold,
        quote_spent: summary.quote_spent,
        halt_reason: summary.halt_reason,
        risk_ack_at: summary.risk_ack_at,
        created_at: summary.created_at,
        updated_at: summary.updated_at,
        latest_event: latest.map(event_view),
        open_orders,
        fees_paid: fees.to_string(),
    })
}

#[utoipa::path(
    post,
    path = "/api/bots",
    request_body = CreateBotRequest,
    responses(
        (status = 200, description = "Draft bot", body = BotView),
        (status = 400, description = "Invalid configuration", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot create a bot", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn create_bot(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateBotRequest>,
) -> Result<Json<BotView>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let bot = strategy::create_bot(
        &state.db,
        account.id,
        &body.market_id,
        &body.kind,
        &body.config,
    )
    .await?;
    Ok(Json(view(&bot)))
}

#[utoipa::path(
    get,
    path = "/api/bots",
    responses(
        (status = 200, description = "Bots owned by the session", body = BotList),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot list bots", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn list_bots(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<BotList>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let bots = state
        .db
        .list_user_bots(account.id, crate::venue::id())
        .await?;
    Ok(Json(BotList {
        bots: bots.iter().map(view).collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/api/bots/{id}",
    params(("id" = Uuid, Path, description = "Bot id")),
    responses(
        (status = 200, description = "Bot, latest event, open orders and fees", body = BotDetail),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot read a bot", body = ErrorResponse),
        (status = 404, description = "Bot not found", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn get_bot(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<BotDetail>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let bot = state.db.user_bot_for_account(id, account.id).await?;
    Ok(Json(detail(&state, &bot).await?))
}

#[utoipa::path(
    post,
    path = "/api/bots/{id}/arm",
    params(("id" = Uuid, Path, description = "Bot id")),
    request_body = ArmBotRequest,
    responses(
        (status = 200, description = "Bot is running", body = BotDetail),
        (status = 400, description = "Risk acknowledgement or daily loss", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot arm a bot", body = ErrorResponse),
        (status = 404, description = "Bot not found", body = ErrorResponse),
        (status = 409, description = "Bots are halted", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn arm_bot(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<ArmBotRequest>,
) -> Result<Json<BotDetail>> {
    session_only(&headers)?;
    if !body.risk_ack {
        return Err(ExchangeError::RiskAck);
    }
    let acknowledged: u128 = body
        .max_quote_locked
        .parse()
        .map_err(|_| ExchangeError::RiskAck)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    strategy::arm_bot(&state.db, &state.engine_tx, account.id, id, acknowledged).await?;
    let bot = state.db.user_bot_for_account(id, account.id).await?;
    Ok(Json(detail(&state, &bot).await?))
}

#[utoipa::path(
    post,
    path = "/api/bots/{id}/pause",
    params(("id" = Uuid, Path, description = "Bot id")),
    responses(
        (status = 200, description = "Bot is paused", body = BotDetail),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Missing trade permission", body = ErrorResponse),
        (status = 404, description = "Bot not found", body = ErrorResponse),
        (status = 409, description = "Bot is halted", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn pause_bot(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    Path(id): Path<Uuid>,
    auth::RawBody(body): auth::RawBody,
) -> Result<Json<BotDetail>> {
    let account = control_account(&state, &headers, &uri, &body, peer).await?;
    strategy::pause_bot(&state.db, &state.engine_tx, account.id, id).await?;
    let bot = state.db.user_bot_for_account(id, account.id).await?;
    Ok(Json(detail(&state, &bot).await?))
}

#[utoipa::path(
    post,
    path = "/api/bots/{id}/resume",
    params(("id" = Uuid, Path, description = "Bot id")),
    responses(
        (status = 200, description = "Bot is running", body = BotDetail),
        (status = 400, description = "Daily loss", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Missing trade permission", body = ErrorResponse),
        (status = 404, description = "Bot not found", body = ErrorResponse),
        (status = 409, description = "Bot or venue is halted", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn resume_bot(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    Path(id): Path<Uuid>,
    auth::RawBody(body): auth::RawBody,
) -> Result<Json<BotDetail>> {
    let account = control_account(&state, &headers, &uri, &body, peer).await?;
    strategy::resume_bot(&state.db, &state.engine_tx, account.id, id).await?;
    let bot = state.db.user_bot_for_account(id, account.id).await?;
    Ok(Json(detail(&state, &bot).await?))
}

#[utoipa::path(
    post,
    path = "/api/bots/{id}/stop",
    params(("id" = Uuid, Path, description = "Bot id")),
    responses(
        (status = 200, description = "Bot is stopped", body = BotDetail),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Missing trade permission", body = ErrorResponse),
        (status = 404, description = "Bot not found", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn stop_bot(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    Path(id): Path<Uuid>,
    auth::RawBody(body): auth::RawBody,
) -> Result<Json<BotDetail>> {
    let account = control_account(&state, &headers, &uri, &body, peer).await?;
    strategy::stop_bot(&state.db, &state.engine_tx, account.id, id).await?;
    let bot = state.db.user_bot_for_account(id, account.id).await?;
    Ok(Json(detail(&state, &bot).await?))
}

#[utoipa::path(
    post,
    path = "/api/bots/backtests",
    request_body = BacktestRequest,
    responses(
        (status = 200, description = "Finished run", body = BacktestResult),
        (status = 202, description = "Over 50 000 candles. Read the result by id", body = BacktestAccepted),
        (status = 400, description = "Invalid range, configuration or candle gap", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Missing read permission", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn create_backtest(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    auth::RawBody(raw): auth::RawBody,
) -> Result<Response> {
    let account = read_account(&state, &headers, "POST", &uri, &raw, peer).await?;
    let body: Value =
        serde_json::from_slice(&raw).map_err(|_| ExchangeError::InvalidParameter {
            message: "backtest body is not JSON".to_string(),
        })?;
    Ok(
        match backtest::submit(&state.db, account.id, &body).await? {
            backtest::Outcome::Ready(result) => (StatusCode::OK, Json(result)).into_response(),
            backtest::Outcome::Accepted(id) => {
                (StatusCode::ACCEPTED, Json(BacktestAccepted { id })).into_response()
            }
        },
    )
}

#[utoipa::path(
    get,
    path = "/api/bots/backtests/{id}",
    params(("id" = Uuid, Path, description = "Backtest id")),
    responses(
        (status = 200, description = "Run status and result", body = BacktestRecord),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Missing read permission", body = ErrorResponse),
        (status = 404, description = "Not found", body = ErrorResponse)
    ),
    tag = "bots"
)]
pub async fn get_backtest(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    Path(id): Path<Uuid>,
) -> Result<Json<BacktestRecord>> {
    let account = read_account(&state, &headers, "GET", &uri, &[], peer).await?;
    Ok(Json(backtest::load(&state.db, account.id, id).await?))
}
