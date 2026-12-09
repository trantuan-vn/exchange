use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use k256::ecdsa::{RecoveryId, Signature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use sha3::Keccak256;
use uuid::Uuid;

use crate::db::accounts::{nonce_expiry, session_expiry};
use crate::db::Db;
use crate::errors::ExchangeError;
use crate::models::api::{SessionRequest, SessionResponse};
use crate::models::domain::{Account, OrderSource};
use crate::venue;

const SKEW: i64 = 60_000;

/// `POST /api/preview` has no `command_id`; its signature message carries this literal instead.
pub const PREVIEW_COMMAND_ID: &str = "preview";

pub fn canonical_json(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|key| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(key).unwrap_or_default(),
                        canonical_json(&map[key])
                    )
                })
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        serde_json::Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", parts.join(","))
        }
        other => serde_json::to_string(other).unwrap_or_else(|_| "null".to_string()),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn command_message(
    signing_address: &str,
    command_id: &str,
    issued_at: i64,
    nonce: &str,
    payload_without_signature: &serde_json::Value,
) -> String {
    let digest = sha256_hex(canonical_json(payload_without_signature).as_bytes());
    format!(
        "exchange.command.v1\n{}\n{}\n{}\n{}\n{}",
        signing_address.to_ascii_lowercase(),
        command_id,
        issued_at,
        nonce,
        digest
    )
}

pub fn session_message(signing_address: &str, nonce: &str, issued_at: i64) -> String {
    format!(
        "exchange.session.v1\n{}\n{}\n{}",
        signing_address.to_ascii_lowercase(),
        nonce,
        issued_at
    )
}

pub fn recover_address(message: &str, signature_hex: &str) -> Result<String, ExchangeError> {
    let bytes = hex::decode(signature_hex.trim().trim_start_matches("0x"))
        .map_err(|_| ExchangeError::BadSignature)?;
    if bytes.len() != 65 {
        return Err(ExchangeError::BadSignature);
    }
    let signature = Signature::from_slice(&bytes[..64]).map_err(|_| ExchangeError::BadSignature)?;
    let recovery_byte = match bytes[64] {
        0 | 1 => bytes[64],
        27 | 28 => bytes[64] - 27,
        _ => return Err(ExchangeError::BadSignature),
    };
    let recovery_id =
        RecoveryId::try_from(recovery_byte).map_err(|_| ExchangeError::BadSignature)?;
    let hash = personal_hash(message);
    let key = VerifyingKey::recover_from_prehash(&hash, &signature, recovery_id)
        .map_err(|_| ExchangeError::BadSignature)?;
    Ok(address_of(&key))
}

pub fn sign_personal(secret: &[u8], message: &str) -> Result<(String, String), ExchangeError> {
    let signing_key = SigningKey::from_slice(secret).map_err(|_| ExchangeError::BadSignature)?;
    let address = address_of(signing_key.verifying_key());
    let hash = personal_hash(message);
    let (signature, recovery) = signing_key
        .sign_prehash_recoverable(&hash)
        .map_err(|_| ExchangeError::BadSignature)?;
    let mut bytes = signature.to_bytes().to_vec();
    bytes.push(recovery.to_byte() + 27);
    Ok((address, hex::encode(bytes)))
}

fn personal_hash(message: &str) -> [u8; 32] {
    let prefix = format!("\u{19}Ethereum Signed Message:\n{}", message.len());
    let mut hasher = Keccak256::new();
    hasher.update(prefix.as_bytes());
    hasher.update(message.as_bytes());
    hasher.finalize().into()
}

fn address_of(key: &VerifyingKey) -> String {
    let encoded = key.to_encoded_point(false);
    let public = &encoded.as_bytes()[1..];
    let mut hasher = Keccak256::new();
    hasher.update(public);
    let digest = hasher.finalize();
    format!("0x{}", hex::encode(&digest[12..]))
}

fn fresh(issued_at: i64) -> Result<(), ExchangeError> {
    let now = Utc::now().timestamp_millis();
    if (now - issued_at).abs() > SKEW {
        return Err(ExchangeError::BadSignature);
    }
    Ok(())
}

pub async fn open_session(
    db: &Db,
    request: &SessionRequest,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> Result<SessionResponse, ExchangeError> {
    fresh(request.issued_at)?;
    let message = session_message(&request.signing_address, &request.nonce, request.issued_at);
    let recovered = recover_address(&message, &request.signature)?;
    if !recovered.eq_ignore_ascii_case(request.signing_address.trim()) {
        return Err(ExchangeError::BadSignature);
    }
    let (account, _) = db.get_or_create_account(&request.signing_address).await?;
    let now = Utc::now();
    db.claim_nonce(&request.nonce, account.id, nonce_expiry(now))
        .await?;
    issue_session(db, account.id, ip, user_agent).await
}

/// Bearer token for an account that has already been authenticated.
/// The stored value is the SHA-256 of the token. `expires_at` is an absolute TTL.
pub async fn issue_session(
    db: &Db,
    account_id: Uuid,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> Result<SessionResponse, ExchangeError> {
    let token = new_token();
    let expires_at = session_expiry(Utc::now());
    db.create_session(
        account_id,
        &sha256_bytes(&token),
        expires_at,
        ip,
        user_agent,
    )
    .await?;
    Ok(SessionResponse {
        token,
        account_id,
        expires_at,
    })
}

pub async fn account_from_bearer(db: &Db, headers: &HeaderMap) -> Result<Account, ExchangeError> {
    let token = bearer(headers).ok_or(ExchangeError::Unauthenticated)?;
    let account = db
        .account_for_session_token(&sha256_bytes(&token))
        .await?
        .ok_or(ExchangeError::Unauthenticated)?;
    same_venue(account)
}

/// A session or signing key from another venue's account is refused on this process.
fn same_venue(account: Account) -> Result<Account, ExchangeError> {
    if account.venue_id != venue::id() {
        return Err(ExchangeError::Forbidden);
    }
    Ok(account)
}

pub async fn revoke_bearer(db: &Db, headers: &HeaderMap) -> Result<(), ExchangeError> {
    let token = bearer(headers).ok_or(ExchangeError::Unauthenticated)?;
    db.revoke_session(&sha256_bytes(&token)).await?;
    Ok(())
}

/// Bearer, a per-command signature, or both when they name the same account.
pub async fn authenticate_command(
    db: &Db,
    headers: &HeaderMap,
    body: &serde_json::Value,
    claimed_account: Option<Uuid>,
) -> Result<Account, ExchangeError> {
    authenticate_command_with_source(db, headers, body, claimed_account)
        .await
        .map(|(account, _)| account)
}

/// As [`authenticate_command`], plus the server-assigned source: `ui` when a web-session Bearer is
/// present, `api` when only the command signature authenticates. A `source` in the body is ignored.
pub async fn authenticate_command_with_source(
    db: &Db,
    headers: &HeaderMap,
    body: &serde_json::Value,
    claimed_account: Option<Uuid>,
) -> Result<(Account, OrderSource), ExchangeError> {
    let bearer_account = match bearer(headers) {
        Some(token) => Some(same_venue(
            db.account_for_session_token(&sha256_bytes(&token))
                .await?
                .ok_or(ExchangeError::Unauthenticated)?,
        )?),
        None => None,
    };
    let source = if bearer_account.is_some() {
        OrderSource::Ui
    } else {
        OrderSource::Api
    };
    let signature = body.get("signature").and_then(|value| value.as_str());
    let signed_account = if let Some(signature) = signature {
        let signing_address = body
            .get("signing_address")
            .and_then(|value| value.as_str())
            .ok_or(ExchangeError::BadSignature)?;
        let nonce = body
            .get("nonce")
            .and_then(|value| value.as_str())
            .ok_or(ExchangeError::BadSignature)?;
        let issued_at = body
            .get("issued_at")
            .and_then(|value| value.as_i64())
            .ok_or(ExchangeError::BadSignature)?;
        let command_id = match body.get("command_id") {
            None => PREVIEW_COMMAND_ID,
            Some(value) => value.as_str().ok_or(ExchangeError::BadSignature)?,
        };
        fresh(issued_at)?;
        let mut payload = body.clone();
        if let Some(object) = payload.as_object_mut() {
            object.remove("signature");
        }
        let message = command_message(signing_address, command_id, issued_at, nonce, &payload);
        let recovered = recover_address(&message, signature)?;
        if !recovered.eq_ignore_ascii_case(signing_address) {
            return Err(ExchangeError::BadSignature);
        }
        let account = same_venue(
            db.find_account_by_address(signing_address)
                .await?
                .ok_or(ExchangeError::Unauthenticated)?,
        )?;
        db.claim_nonce(nonce, account.id, nonce_expiry(Utc::now()))
            .await?;
        Some(account)
    } else {
        None
    };

    let account = match (bearer_account, signed_account) {
        (Some(bearer_account), Some(signed_account)) => {
            if bearer_account.id != signed_account.id {
                return Err(ExchangeError::Forbidden);
            }
            bearer_account
        }
        (Some(account), None) | (None, Some(account)) => account,
        (None, None) => return Err(ExchangeError::Unauthenticated),
    };
    if claimed_account.is_some_and(|claimed| claimed != account.id) {
        return Err(ExchangeError::Forbidden);
    }
    Ok((account, source))
}

/// Raw `User-Agent` bytes; empty when the header is absent.
pub fn user_agent(headers: &HeaderMap) -> &[u8] {
    headers
        .get(axum::http::header::USER_AGENT)
        .map(|value| value.as_bytes())
        .unwrap_or_default()
}

/// Connection peer address. Present when the server is started with
/// `into_make_service_with_connect_info::<SocketAddr>()`, otherwise `None`.
pub struct PeerIp(pub Option<IpAddr>);

impl<S: Send + Sync> FromRequestParts<S> for PeerIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(PeerIp(
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(addr)| addr.ip()),
        ))
    }
}

pub fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    value.strip_prefix("Bearer ").map(str::to_string)
}

/// `TRUST_PROXY` is off unless set to `1`, `true`, or `yes`.
pub fn trust_proxy() -> bool {
    std::env::var("TRUST_PROXY")
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes"
            )
        })
        .unwrap_or(false)
}

/// Header-derived client IP. With `TRUST_PROXY` off, `X-Forwarded-For` is never read and this
/// returns `None`; callers must use the connection peer address instead (see [`resolve_client_ip`]).
/// With it on, the first entry of `X-Forwarded-For` that parses as an IP address wins.
pub fn client_ip(headers: &HeaderMap) -> Option<String> {
    if !trust_proxy() {
        return None;
    }
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())?
        .split(',')
        .find_map(|entry| entry.trim().parse::<IpAddr>().ok())
        .map(|ip| ip.to_string())
}

/// Client IP from the trusted proxy header when enabled, otherwise from the connection peer.
pub fn resolve_client_ip(headers: &HeaderMap, peer: Option<IpAddr>) -> Option<String> {
    if trust_proxy() {
        client_ip(headers)
    } else {
        peer.map(|ip| ip.to_string())
    }
}

pub fn token_hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn sha256_bytes(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn new_token() -> String {
    let mut bytes = [0u8; 32];
    use rand::RngCore;
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

#[allow(dead_code)]
pub fn status_of(error: &ExchangeError) -> StatusCode {
    match error {
        ExchangeError::Unauthenticated | ExchangeError::BadSignature => StatusCode::UNAUTHORIZED,
        ExchangeError::Forbidden => StatusCode::FORBIDDEN,
        _ => StatusCode::BAD_REQUEST,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_sign_round_trip() {
        let secret =
            hex::decode("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
                .unwrap();
        let (address, _) = sign_personal(&secret, "address").unwrap();
        let message = session_message(&address, "nonce-1", 1_700_000_000_000);
        let (_, signature) = sign_personal(&secret, &message).unwrap();
        let recovered = recover_address(&message, &signature).unwrap();
        assert_eq!(recovered.to_ascii_lowercase(), address.to_ascii_lowercase());
    }
}
