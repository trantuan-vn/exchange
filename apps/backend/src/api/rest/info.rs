use axum::extract::State;
use axum::http::{HeaderMap, Uri};
use axum::response::Json;

use crate::auth::{self, ApiKeyRequest, ApiKeyUse, PeerIp};
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::{InfoRequest, InfoResponse};

/// Get information about tokens, markets, etc.
#[utoipa::path(
    post,
    path = "/api/info",
    request_body = InfoRequest,
    responses(
        (status = 200, description = "Success", body = InfoResponse),
        (status = 400, description = "Invalid request", body = ErrorResponse),
        (status = 404, description = "Resource not found", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = ErrorResponse)
    ),
    tag = "info"
)]
pub async fn info(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    auth::RawBody(raw): auth::RawBody,
) -> Result<Json<InfoResponse>> {
    if auth::api_key_attempt(&headers) {
        auth::authenticate_api_key(
            &state.db,
            &state.api_key_limits,
            ApiKeyRequest {
                headers: &headers,
                method: "POST",
                path_and_query: auth::path_and_query(&uri),
                body: &raw,
                peer,
                use_kind: ApiKeyUse::Read,
                claimed_account: None,
                command_id: None,
            },
        )
        .await?;
    }
    let request: InfoRequest =
        serde_json::from_slice(&raw).map_err(|_| ExchangeError::InvalidParameter {
            message: "unrecognized info query".to_string(),
        })?;
    match request {
        InfoRequest::TokenDetails { ticker } => {
            let token = state.db.get_token(&ticker).await?;
            Ok(Json(InfoResponse::TokenDetails { token }))
        }
        InfoRequest::MarketDetails { market_id } => {
            let market = state.db.get_market(&market_id).await?;
            Ok(Json(InfoResponse::MarketDetails {
                market: market.into(),
            }))
        }
        InfoRequest::AllMarkets => {
            let markets = state.db.list_markets().await?;
            Ok(Json(InfoResponse::AllMarkets {
                markets: markets.into_iter().map(|m| m.into()).collect(),
            }))
        }
        InfoRequest::AllTokens => {
            let tokens = state.db.list_tokens().await?;
            Ok(Json(InfoResponse::AllTokens { tokens }))
        }
    }
}
