use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;

use crate::auth;
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::{DripRequest, DripResponse};
use crate::models::domain::EngineEvent;

/// Credit the authenticated account from the opening ledger. Test builds only.
#[utoipa::path(
    post,
    path = "/api/drip",
    request_body = DripRequest,
    responses(
        (status = 200, description = "Tokens dripped", body = DripResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 404, description = "Token not found", body = ErrorResponse)
    ),
    tag = "drip"
)]
pub async fn drip(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(request): Json<DripRequest>,
) -> Result<Json<DripResponse>> {
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    match request {
        DripRequest::Faucet {
            token_ticker,
            amount,
        } => {
            let amount_value = amount
                .parse::<u128>()
                .map_err(|_| ExchangeError::InvalidAmount)?;
            let balance = state
                .db
                .credit_opening(account.id, &token_ticker, amount_value)
                .await?;
            let _ = state.event_tx.send(EngineEvent::BalanceUpdated {
                balance: balance.clone(),
            });
            Ok(Json(DripResponse::Faucet {
                account_id: account.id,
                token_ticker,
                amount,
                available: balance.available.to_string(),
                locked: balance.locked.to_string(),
            }))
        }
    }
}
