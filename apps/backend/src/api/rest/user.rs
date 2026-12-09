use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use serde_json::Value;

use crate::auth;
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::{UserRequest, UserResponse};
use crate::models::domain::OrderStatus;

#[utoipa::path(
    post,
    path = "/api/user",
    request_body = UserRequest,
    responses(
        (status = 200, description = "Success", body = UserResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Forbidden", body = ErrorResponse)
    ),
    tag = "user"
)]
pub async fn user(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<UserResponse>> {
    let request: UserRequest =
        serde_json::from_value(body.clone()).map_err(|_| ExchangeError::InvalidParameter {
            message: "unrecognized user query".to_string(),
        })?;
    let account = if body.get("signature").is_some() {
        auth::authenticate_command(&state.db, &headers, &body, request.account_id()).await?
    } else {
        let account = auth::account_from_bearer(&state.db, &headers).await?;
        if request
            .account_id()
            .is_some_and(|claimed| claimed != account.id)
        {
            return Err(ExchangeError::Forbidden);
        }
        account
    };

    match request {
        UserRequest::Orders {
            market_id,
            status,
            limit,
            ..
        } => {
            let status = match status.as_deref() {
                Some(value) => Some(value.parse::<OrderStatus>().map_err(|_| {
                    ExchangeError::InvalidParameter {
                        message: format!("invalid status {value}"),
                    }
                })?),
                None => None,
            };
            let orders = state
                .db
                .list_orders_for_account(
                    account.id,
                    market_id.as_deref(),
                    status,
                    limit.unwrap_or(100),
                )
                .await?;
            Ok(Json(UserResponse::Orders {
                orders: orders.into_iter().map(Into::into).collect(),
            }))
        }
        UserRequest::Balances { .. } => {
            let balances = state.db.list_balances(account.id).await?;
            Ok(Json(UserResponse::Balances {
                balances: balances.into_iter().map(Into::into).collect(),
            }))
        }
        UserRequest::Trades {
            market_id, limit, ..
        } => {
            let trades = state
                .db
                .list_trades_for_account(account.id, market_id.as_deref(), limit.unwrap_or(100))
                .await?;
            Ok(Json(UserResponse::Trades {
                trades: trades.into_iter().map(Into::into).collect(),
            }))
        }
        UserRequest::Statement { limit, .. } => {
            let lines = state
                .db
                .list_statement_lines(account.id, limit.unwrap_or(100))
                .await?;
            Ok(Json(UserResponse::Statement { lines }))
        }
    }
}
