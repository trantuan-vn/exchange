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
use crate::models::domain::Account;

const SKEW: i64 = 60_000;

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
    let recovery_id = RecoveryId::try_from(recovery_byte).map_err(|_| ExchangeError::BadSignature)?;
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
    db.claim_nonce(&request.nonce, account.id, nonce_expiry(now)).await?;
    let token = new_token();
    let expires_at = session_expiry(now);
    db.create_session(account.id, &sha256_bytes(&token), expires_at, ip, user_agent)
        .await?;
    Ok(SessionResponse {
        token,
        account_id: account.id,
        expires_at,
    })
}

pub async fn account_from_bearer(db: &Db, headers: &HeaderMap) -> Result<Account, ExchangeError> {
    let token = bearer(headers).ok_or(ExchangeError::Unauthenticated)?;
    db.account_for_session_token(&sha256_bytes(&token))
        .await?
        .ok_or(ExchangeError::Unauthenticated)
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
    let bearer_account = match bearer(headers) {
        Some(token) => Some(
            db.account_for_session_token(&sha256_bytes(&token))
                .await?
                .ok_or(ExchangeError::Unauthenticated)?,
        ),
        None => None,
    };
    let signature = body.get("signature").and_then(|value| value.as_str());
    let signed_account = if let Some(signature) = signature {
        let signing_address = body
            .get("signing_address")
            .and_then(|value| value.as_str())
            .ok_or(ExchangeError::BadSignature)?;
        let nonce = body.get("nonce").and_then(|value| value.as_str()).ok_or(ExchangeError::BadSignature)?;
        let issued_at = body.get("issued_at").and_then(|value| value.as_i64()).ok_or(ExchangeError::BadSignature)?;
        let command_id = body
            .get("command_id")
            .and_then(|value| value.as_str())
            .ok_or(ExchangeError::BadSignature)?;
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
        let account = db
            .find_account_by_address(signing_address)
            .await?
            .ok_or(ExchangeError::Unauthenticated)?;
        db.claim_nonce(nonce, account.id, nonce_expiry(Utc::now())).await?;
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
    Ok(account)
}

pub fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(axum::http::header::AUTHORIZATION)?.to_str().ok()?;
    value.strip_prefix("Bearer ").map(str::to_string)
}

pub fn client_ip(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(',').next().unwrap_or(value).trim().to_string())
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
        let secret = hex::decode("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
        let (address, _) = sign_personal(&secret, "address").unwrap();
        let message = session_message(&address, "nonce-1", 1_700_000_000_000);
        let (_, signature) = sign_personal(&secret, &message).unwrap();
        let recovered = recover_address(&message, &signature).unwrap();
        assert_eq!(recovered.to_ascii_lowercase(), address.to_ascii_lowercase());
    }
}
