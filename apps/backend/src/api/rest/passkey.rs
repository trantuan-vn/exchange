use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;

use crate::auth::{self, PeerIp};
use crate::errors::{ErrorResponse, Result};
use crate::models::api::{
    PasskeyLoginOptions, PasskeyLoginRequest, PasskeyRegisterOptions, PasskeyRegisterRequest,
    PasskeySessionResponse,
};
use crate::passkey;
use crate::venue;

fn user_agent_string(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

#[utoipa::path(
    post,
    path = "/api/passkey/register/options",
    responses(
        (status = 200, description = "WebAuthn registration options", body = PasskeyRegisterOptions)
    ),
    tag = "api"
)]
pub async fn register_options(
    State(state): State<crate::AppState>,
) -> Result<Json<PasskeyRegisterOptions>> {
    Ok(Json(passkey::begin_register(&state.db).await?))
}

#[utoipa::path(
    post,
    path = "/api/passkey/register",
    request_body = PasskeyRegisterRequest,
    responses(
        (status = 200, description = "Passkey registered and session opened", body = PasskeySessionResponse),
        (status = 401, description = "Bad attestation", body = ErrorResponse)
    ),
    tag = "api"
)]
pub async fn register(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    Json(request): Json<PasskeyRegisterRequest>,
) -> Result<Json<PasskeySessionResponse>> {
    let ip = auth::resolve_client_ip(&headers, peer);
    let session = passkey::finish_register(
        &state.db,
        &request,
        ip.as_deref(),
        user_agent_string(&headers).as_deref(),
    )
    .await?;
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
    post,
    path = "/api/passkey/login/options",
    responses((status = 200, description = "WebAuthn assertion options", body = PasskeyLoginOptions)),
    tag = "api"
)]
pub async fn login_options(
    State(state): State<crate::AppState>,
) -> Result<Json<PasskeyLoginOptions>> {
    Ok(Json(passkey::begin_login(&state.db).await?))
}

#[utoipa::path(
    post,
    path = "/api/passkey/login",
    request_body = PasskeyLoginRequest,
    responses(
        (status = 200, description = "Session opened", body = PasskeySessionResponse),
        (status = 401, description = "Bad assertion", body = ErrorResponse)
    ),
    tag = "api"
)]
pub async fn login(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    Json(request): Json<PasskeyLoginRequest>,
) -> Result<Json<PasskeySessionResponse>> {
    let ip = auth::resolve_client_ip(&headers, peer);
    let session = passkey::finish_login(
        &state.db,
        &request,
        ip.as_deref(),
        user_agent_string(&headers).as_deref(),
    )
    .await?;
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
