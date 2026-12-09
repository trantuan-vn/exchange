use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;

use crate::auth::{self, PeerIp};
use crate::errors::{ErrorResponse, Result};
use crate::models::api::{SessionRequest, SessionResponse};
use crate::venue;

#[utoipa::path(
    post,
    path = "/api/session",
    request_body = SessionRequest,
    responses(
        (status = 200, description = "Session opened", body = SessionResponse),
        (status = 401, description = "Bad signature", body = ErrorResponse)
    ),
    tag = "api"
)]
pub async fn open_session(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    Json(request): Json<SessionRequest>,
) -> Result<Json<SessionResponse>> {
    let user_agent = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let ip = auth::resolve_client_ip(&headers, peer);
    let session =
        auth::open_session(&state.db, &request, ip.as_deref(), user_agent.as_deref()).await?;
    if venue::is_vn() {
        state
            .db
            .upsert_device(
                session.account_id,
                auth::user_agent(&headers),
                ip.as_deref(),
            )
            .await?;
    }
    Ok(Json(session))
}

#[utoipa::path(
    delete,
    path = "/api/session",
    responses(
        (status = 200, description = "Session revoked"),
        (status = 401, description = "Unauthenticated", body = ErrorResponse)
    ),
    tag = "api"
)]
pub async fn close_session(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>> {
    auth::revoke_bearer(&state.db, &headers).await?;
    Ok(Json(serde_json::json!({ "revoked": true })))
}
