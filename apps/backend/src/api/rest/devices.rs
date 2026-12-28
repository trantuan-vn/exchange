//! Devices recorded for the signed-in account.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::auth::{self, PeerIp};
use crate::db::devices::ua_hash;
use crate::errors::{ErrorResponse, ExchangeError, Result};

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct DeviceView {
    pub id: Uuid,
    pub user_agent: String,
    pub first_ip: Option<String>,
    pub last_ip: Option<String>,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub current: bool,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct DeviceList {
    pub devices: Vec<DeviceView>,
}

fn session_only(headers: &HeaderMap) -> Result<()> {
    if auth::api_key_attempt(headers) {
        return Err(ExchangeError::ApiKeyScope);
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/api/devices",
    responses(
        (status = 200, description = "Devices recorded for this account", body = DeviceList),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot list devices", body = ErrorResponse)
    ),
    tag = "user"
)]
pub async fn list_devices(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
) -> Result<Json<DeviceList>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let user_agent = auth::user_agent(&headers);
    let ip = auth::resolve_client_ip(&headers, peer);
    state
        .db
        .upsert_device(account.id, user_agent, ip.as_deref())
        .await?;
    let current_hash = ua_hash(user_agent);
    let devices = state
        .db
        .list_devices(account.id)
        .await?
        .into_iter()
        .map(|row| DeviceView {
            current: row.ua_hash.as_slice() == current_hash.as_slice(),
            id: row.id,
            user_agent: row.user_agent,
            first_ip: row.first_ip,
            last_ip: row.last_ip,
            first_seen_at: row.first_seen_at,
            last_seen_at: row.last_seen_at,
        })
        .collect();
    Ok(Json(DeviceList { devices }))
}
