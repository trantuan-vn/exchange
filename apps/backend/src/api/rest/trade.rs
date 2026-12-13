use axum::extract::State;
use axum::http::{HeaderMap, Uri};
use axum::Json;
use serde_json::Value;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::auth::{self, ApiKeyRequest, ApiKeyUse, PeerIp};
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::{TradeRequest, TradeResponse};
use crate::models::domain::{
    CancelAllCommand, CancelCommand, CommandBody, EngineRequest, OrderSource, PlaceCommand, Side,
};
use crate::venue;

#[utoipa::path(
    post,
    path = "/api/trade",
    request_body = TradeRequest,
    responses(
        (status = 200, description = "Success", body = TradeResponse),
        (status = 400, description = "Invalid request", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse),
        (status = 404, description = "Order not found", body = ErrorResponse),
        (status = 409, description = "Command conflict", body = ErrorResponse),
        (status = 429, description = "Account queue is full", body = ErrorResponse),
        (status = 503, description = "Market queue is full or shedding", body = ErrorResponse)
    ),
    tag = "trade"
)]
pub async fn trade(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    auth::RawBody(raw): auth::RawBody,
) -> Result<Json<TradeResponse>> {
    let body: Value =
        serde_json::from_slice(&raw).map_err(|_| ExchangeError::InvalidParameter {
            message: "unrecognized trade command".to_string(),
        })?;
    if let Some(object) = body.as_object() {
        for key in ["leverage", "margin", "reduce_only", "stop_price"] {
            if object.contains_key(key) {
                return Err(ExchangeError::ProductOutOfScope);
            }
        }
    }
    if let Some(claimed) = body.get("venue_id").and_then(|value| value.as_str()) {
        if !claimed.eq_ignore_ascii_case(venue::id()) {
            crate::metrics::inc_venue_mismatch();
            return Err(ExchangeError::VenueMismatch);
        }
    }
    if body.get("source").is_some() {
        let house = match body.get("signing_address").and_then(|value| value.as_str()) {
            Some(address) => state
                .db
                .find_account_by_address(address)
                .await?
                .is_some_and(|account| account.kind == "house"),
            None => false,
        };
        if !house {
            return Err(ExchangeError::InvalidParameter {
                message: "source is assigned by the server".to_string(),
            });
        }
    }
    let request: TradeRequest =
        serde_json::from_value(body.clone()).map_err(|_| ExchangeError::InvalidParameter {
            message: "unrecognized trade command".to_string(),
        })?;
    let (account, source) = if auth::api_key_attempt(&headers) {
        let account = auth::authenticate_api_key(
            &state.db,
            &state.api_key_limits,
            ApiKeyRequest {
                headers: &headers,
                method: "POST",
                path_and_query: auth::path_and_query(&uri),
                body: &raw,
                peer,
                use_kind: ApiKeyUse::Trade,
                claimed_account: request.account_id(),
            },
        )
        .await?;
        (account, OrderSource::Api)
    } else {
        auth::authenticate_command_with_source(&state.db, &headers, &body, request.account_id())
            .await?
    };
    let source = if account.kind == "house" {
        OrderSource::HouseBot
    } else {
        source
    };
    let ip = auth::resolve_client_ip(&headers, peer);
    let device_id = if venue::is_vn() {
        if ip.is_none() {
            return Err(ExchangeError::ClientIpRequired);
        }
        Some(
            state
                .db
                .upsert_device(account.id, auth::user_agent(&headers), ip.as_deref())
                .await?,
        )
    } else {
        None
    };
    match request {
        TradeRequest::PlaceOrder {
            command_id,
            market_id,
            side,
            order_type,
            price,
            size,
            ..
        } => {
            let price_value = price
                .parse::<u128>()
                .map_err(|_| ExchangeError::InvalidPrice)?;
            let size_value = size
                .parse::<u128>()
                .map_err(|_| ExchangeError::InvalidSize)?;
            let command_body = CommandBody::Place {
                market_id: market_id.clone(),
                side,
                order_type,
                price: price_value.to_string(),
                size: size_value.to_string(),
            };
            let (response_tx, response_rx) = oneshot::channel();
            state
                .engine_tx
                .send(EngineRequest::Place(PlaceCommand {
                    command_id,
                    account_id: account.id,
                    order_id: Uuid::new_v4(),
                    market_id,
                    side,
                    order_type,
                    price: price_value,
                    size: size_value,
                    request: command_body,
                    ip,
                    device_id,
                    source: Some(source),
                    response_tx: Some(response_tx),
                }))
                .await
                .map_err(|_| ExchangeError::EngineSendFailed)?;
            let placed = response_rx
                .await
                .map_err(|_| ExchangeError::EngineReceiveFailed)??;
            Ok(Json(TradeResponse::PlaceOrder {
                order: placed.order,
                trades: placed.trades,
            }))
        }
        TradeRequest::CancelOrder {
            command_id,
            order_id,
            ..
        } => {
            let parsed = Uuid::parse_str(&order_id)?;
            let (response_tx, response_rx) = oneshot::channel();
            state
                .engine_tx
                .send(EngineRequest::Cancel(CancelCommand {
                    command_id,
                    account_id: account.id,
                    order_id: parsed,
                    request: CommandBody::Cancel { order_id },
                    ip,
                    device_id,
                    response_tx: Some(response_tx),
                }))
                .await
                .map_err(|_| ExchangeError::EngineSendFailed)?;
            let cancelled = response_rx
                .await
                .map_err(|_| ExchangeError::EngineReceiveFailed)??;
            Ok(Json(TradeResponse::CancelOrder {
                order_id: cancelled.order_id,
            }))
        }
        TradeRequest::CancelAllOrders {
            command_id,
            market_id,
            ..
        } => {
            let (response_tx, response_rx) = oneshot::channel();
            state
                .engine_tx
                .send(EngineRequest::CancelAll(CancelAllCommand {
                    command_id,
                    account_id: account.id,
                    market_id: market_id.clone(),
                    request: CommandBody::CancelAll { market_id },
                    ip,
                    device_id,
                    response_tx: Some(response_tx),
                }))
                .await
                .map_err(|_| ExchangeError::EngineSendFailed)?;
            let cancelled = response_rx
                .await
                .map_err(|_| ExchangeError::EngineReceiveFailed)??;
            Ok(Json(TradeResponse::CancelAllOrders {
                cancelled_order_ids: cancelled.cancelled_order_ids,
                count: cancelled.count,
            }))
        }
    }
}

#[allow(dead_code)]
fn _side(side: Side) -> Side {
    side
}
