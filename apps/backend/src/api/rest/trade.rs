use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use serde_json::Value;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::auth::{self, client_ip};
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::{TradeRequest, TradeResponse};
use crate::models::domain::{CancelAllCommand, CancelCommand, CommandBody, EngineRequest, PlaceCommand, Side};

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
        (status = 409, description = "Command conflict", body = ErrorResponse)
    ),
    tag = "trade"
)]
pub async fn trade(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<TradeResponse>> {
    let request: TradeRequest = serde_json::from_value(body.clone()).map_err(|_| ExchangeError::InvalidParameter {
        message: "unrecognized trade command".to_string(),
    })?;
    let account = auth::authenticate_command(&state.db, &headers, &body, request.account_id()).await?;
    let ip = client_ip(&headers);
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
            let price_value = price.parse::<u128>().map_err(|_| ExchangeError::InvalidPrice)?;
            let size_value = size.parse::<u128>().map_err(|_| ExchangeError::InvalidSize)?;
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
                    response_tx: Some(response_tx),
                }))
                .await
                .map_err(|_| ExchangeError::EngineSendFailed)?;
            let placed = response_rx.await.map_err(|_| ExchangeError::EngineReceiveFailed)??;
            Ok(Json(TradeResponse::PlaceOrder {
                order: placed.order,
                trades: placed.trades,
            }))
        }
        TradeRequest::CancelOrder { command_id, order_id, .. } => {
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
                    response_tx: Some(response_tx),
                }))
                .await
                .map_err(|_| ExchangeError::EngineSendFailed)?;
            let cancelled = response_rx.await.map_err(|_| ExchangeError::EngineReceiveFailed)??;
            Ok(Json(TradeResponse::CancelOrder { order_id: cancelled.order_id }))
        }
        TradeRequest::CancelAllOrders { command_id, market_id, .. } => {
            let (response_tx, response_rx) = oneshot::channel();
            state
                .engine_tx
                .send(EngineRequest::CancelAll(CancelAllCommand {
                    command_id,
                    account_id: account.id,
                    market_id: market_id.clone(),
                    request: CommandBody::CancelAll { market_id },
                    ip,
                    response_tx: Some(response_tx),
                }))
                .await
                .map_err(|_| ExchangeError::EngineSendFailed)?;
            let cancelled = response_rx.await.map_err(|_| ExchangeError::EngineReceiveFailed)??;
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
