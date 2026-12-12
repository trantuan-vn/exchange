//! Session-only API key management. The plaintext secret is returned once, on create.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth;
use crate::db::api_keys::ApiKeyPublicRow;
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::kyc::crypto::PiiKeys;
use crate::venue;

/// `vn` refuses a local seal. Tests on `internal` may use the process field key.
pub fn ensure_api_key_seal(keys: &PiiKeys, vn: bool) -> Result<()> {
    if vn && !keys.has_kms() {
        return Err(ExchangeError::InvalidParameter {
            message: "kms is required to create api keys on this venue".to_string(),
        });
    }
    Ok(())
}

#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct CreateApiKeyRequest {
    pub label: String,
    pub can_read: bool,
    pub can_trade: bool,
    pub ip_allowlist: Vec<String>,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ApiKeyCreated {
    pub id: Uuid,
    pub key_id: String,
    pub secret: String,
    pub label: String,
    pub can_read: bool,
    pub can_trade: bool,
    pub ip_allowlist: Vec<String>,
    pub created_at: DateTime<Utc>,
}

impl std::fmt::Debug for ApiKeyCreated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiKeyCreated")
            .field("id", &self.id)
            .field("key_id", &self.key_id)
            .field("secret", &"<redacted>")
            .field("label", &self.label)
            .field("can_read", &self.can_read)
            .field("can_trade", &self.can_trade)
            .finish()
    }
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ApiKeyView {
    pub id: Uuid,
    pub key_id: String,
    pub label: String,
    pub can_read: bool,
    pub can_trade: bool,
    pub ip_allowlist: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ApiKeyList {
    pub keys: Vec<ApiKeyView>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ApiKeyRevoked {
    pub id: Uuid,
    pub revoked_at: DateTime<Utc>,
}

fn session_only(headers: &HeaderMap) -> Result<()> {
    if auth::api_key_attempt(headers) {
        return Err(ExchangeError::ApiKeyScope);
    }
    Ok(())
}

fn validate(request: &CreateApiKeyRequest) -> Result<(String, Vec<String>)> {
    let label = request.label.clone();
    let len = label.chars().count();
    if !(1..=64).contains(&len) {
        return Err(ExchangeError::InvalidParameter {
            message: "label must be 1 to 64 characters".to_string(),
        });
    }
    if !request.can_read && !request.can_trade {
        if venue::is_internal() {
            return Err(ExchangeError::InvalidParameter {
                message: "key needs can_read or can_trade".to_string(),
            });
        }
        return Err(ExchangeError::KeyEmpty);
    }
    let allowlist = auth::normalize_cidrs(&request.ip_allowlist)?;
    if request.can_trade && allowlist.is_empty() {
        return Err(ExchangeError::InvalidParameter {
            message: "trade keys need an IP allowlist".to_string(),
        });
    }
    Ok((label, allowlist))
}

fn new_key_id() -> String {
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("exk_{}", hex::encode(bytes))
}

fn new_secret() -> [u8; 32] {
    let mut secret = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut secret);
    secret
}

fn view(row: ApiKeyPublicRow) -> ApiKeyView {
    ApiKeyView {
        id: row.id,
        key_id: row.key_id,
        label: row.label,
        can_read: row.can_read,
        can_trade: row.can_trade,
        ip_allowlist: row.ip_allowlist,
        created_at: row.created_at,
        revoked_at: row.revoked_at,
        last_used_at: row.last_used_at,
    }
}

fn map_write(error: ExchangeError) -> ExchangeError {
    match error {
        ExchangeError::Database(sqlx::Error::Database(ref db))
            if matches!(db.code().as_deref(), Some("23514" | "22P02")) =>
        {
            ExchangeError::InvalidParameter {
                message: "invalid api key".to_string(),
            }
        }
        other => other,
    }
}

fn is_unique(error: &ExchangeError) -> bool {
    matches!(
        error,
        ExchangeError::Database(sqlx::Error::Database(db))
            if db.code().as_deref() == Some("23505")
    )
}

/// Log line for key creation. It names the key id only.
pub fn api_key_created_log(key_id: &str, account_id: Uuid) -> String {
    format!("api_key_created key_id={key_id} account_id={account_id}")
}

#[utoipa::path(
    post,
    path = "/api/keys",
    request_body = CreateApiKeyRequest,
    responses(
        (status = 200, description = "Key created. The secret is returned once.", body = ApiKeyCreated),
        (status = 400, description = "Invalid key", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot manage keys", body = ErrorResponse)
    ),
    tag = "keys"
)]
pub async fn create_key(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateApiKeyRequest>,
) -> Result<Json<ApiKeyCreated>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let (label, allowlist) = validate(&request)?;
    let keys = PiiKeys::from_env()?;
    ensure_api_key_seal(&keys, venue::is_vn())?;
    let mut secret = new_secret();
    let ciphertext = keys.seal(&secret)?;
    let secret_body = hex::encode(secret);
    let (secret_hex, key_hash, prefix) = if venue::is_internal() {
        (secret_body, None, None)
    } else {
        let token = format!("exk.{}.{secret_body}", venue::id());
        let hash = Sha256::digest(token.as_bytes()).to_vec();
        let prefix = secret_body[..8].to_string();
        (token, Some(hash), Some(prefix))
    };
    auth::wipe(&mut secret);

    for _ in 0..5 {
        let key_id = if venue::is_internal() {
            new_key_id()
        } else {
            format!("exk_{}", &secret_hex[secret_hex.len() - 16..])
        };
        match state
            .db
            .insert_api_key(
                Uuid::new_v4(),
                account.id,
                &label,
                &key_id,
                &ciphertext,
                request.can_read,
                request.can_trade,
                &allowlist,
                key_hash.as_deref(),
                prefix.as_deref(),
            )
            .await
        {
            Ok(row) => {
                log::info!("{}", api_key_created_log(&row.key_id, account.id));
                return Ok(Json(ApiKeyCreated {
                    id: row.id,
                    key_id: row.key_id,
                    secret: secret_hex,
                    label: row.label,
                    can_read: row.can_read,
                    can_trade: row.can_trade,
                    ip_allowlist: row.ip_allowlist,
                    created_at: row.created_at,
                }));
            }
            Err(error) if is_unique(&error) => continue,
            Err(error) => return Err(map_write(error)),
        }
    }
    Err(ExchangeError::Internal("api key id collision".to_string()))
}

#[utoipa::path(
    get,
    path = "/api/keys",
    responses(
        (status = 200, description = "Keys for the session, without secrets", body = ApiKeyList),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot manage keys", body = ErrorResponse)
    ),
    tag = "keys"
)]
pub async fn list_keys(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<ApiKeyList>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let keys = state
        .db
        .list_api_keys(account.id)
        .await?
        .into_iter()
        .map(view)
        .collect();
    Ok(Json(ApiKeyList { keys }))
}

#[utoipa::path(
    post,
    path = "/api/keys/{id}/revoke",
    params(("id" = Uuid, Path, description = "API key id")),
    responses(
        (status = 200, description = "Revoked, including when it was already revoked", body = ApiKeyRevoked),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot manage keys", body = ErrorResponse),
        (status = 404, description = "No such key for this account", body = ErrorResponse)
    ),
    tag = "keys"
)]
pub async fn revoke_key(
    State(state): State<crate::AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<ApiKeyRevoked>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let Some(revoked_at) = state.db.revoke_api_key(id, account.id).await? else {
        return Err(ExchangeError::NotFound);
    };
    Ok(Json(ApiKeyRevoked { id, revoked_at }))
}

#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct WithdrawKeyRequest {
    pub signing_address: String,
    pub nonce: String,
    pub issued_at: i64,
    pub signature: String,
}

#[utoipa::path(
    post,
    path = "/api/keys/{id}/withdraw",
    params(("id" = Uuid, Path, description = "API key id")),
    request_body = WithdrawKeyRequest,
    responses(
        (status = 200, description = "Withdraw flag enabled"),
        (status = 401, description = "Unauthenticated", body = ErrorResponse)
    ),
    tag = "keys"
)]
pub async fn enable_withdraw(
    State(state): State<crate::AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(request): Json<WithdrawKeyRequest>,
) -> Result<Json<serde_json::Value>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    if !account
        .signing_address
        .eq_ignore_ascii_case(request.signing_address.trim())
    {
        return Err(ExchangeError::BadSignature);
    }
    let payload = serde_json::json!({ "key_id": id });
    let message = auth::command_message(
        &request.signing_address,
        "api-key-withdraw",
        request.issued_at,
        &request.nonce,
        &payload,
    );
    let recovered = auth::recover_address(&message, &request.signature)?;
    if !recovered.eq_ignore_ascii_case(request.signing_address.trim()) {
        return Err(ExchangeError::BadSignature);
    }
    state
        .db
        .claim_nonce(
            &request.nonce,
            account.id,
            chrono::Utc::now() + chrono::Duration::minutes(10),
        )
        .await?;
    state.db.set_api_key_withdraw(id, account.id).await?;
    Ok(Json(serde_json::json!({ "id": id, "can_withdraw": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vn_without_kms_refuses_api_keys() {
        let keys = PiiKeys::new([1u8; 32], [2u8; 32]).unwrap();
        assert!(ensure_api_key_seal(&keys, false).is_ok());
        assert!(matches!(
            ensure_api_key_seal(&keys, true),
            Err(ExchangeError::InvalidParameter { .. })
        ));
    }

    #[test]
    fn created_log_names_the_key_not_a_secret() {
        let line = api_key_created_log("exk_0123456789abcdef", Uuid::nil());
        assert!(line.contains("exk_0123456789abcdef"));
        assert!(!line.contains("secret"));
    }
}
