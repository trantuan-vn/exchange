use crate::auth::{self, ApiKeyRequest, ApiKeyUse, PeerIp};
use crate::errors::{ExchangeError, Result};
use crate::models::api::{CandlesRequest, CandlesResponse};
use crate::AppState;
use axum::extract::State;
use axum::http::{HeaderMap, Uri};
use axum::Json;

/// Get OHLCV candles for a market
///
/// POST /api/candles
#[utoipa::path(
    post,
    path = "/api/candles",
    request_body = CandlesRequest,
    responses(
        (status = 200, description = "Candles retrieved successfully", body = CandlesResponse),
        (status = 400, description = "Invalid parameters"),
        (status = 500, description = "Internal server error")
    ),
    tag = "candles"
)]
pub async fn candles(
    State(state): State<AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    auth::RawBody(raw): auth::RawBody,
) -> Result<Json<CandlesResponse>> {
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
    let params: CandlesRequest =
        serde_json::from_slice(&raw).map_err(|_| ExchangeError::InvalidParameter {
            message: "unrecognized candles query".to_string(),
        })?;
    if !["1m", "5m", "15m", "1h", "1d"].contains(&params.interval.as_str()) {
        return Err(ExchangeError::InvalidParameter {
            message: "Invalid interval. Must be one of: 1m, 5m, 15m, 1h, 1d".to_string(),
        });
    }

    let candles = state
        .db
        .get_candles_for_api(
            &params.market_id,
            &params.interval,
            params.from,
            params.to,
            params.count_back,
        )
        .await?;

    Ok(Json(CandlesResponse { candles }))
}
