//! WebAuthn passkeys for the customer site.
//!
//! The server stores a credential id and a P-256 public key on `accounts.id`.
//! It never stores a private key. A successful assertion receives the same
//! bearer session as `POST /api/session`: SHA-256 at rest, absolute TTL.

use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, Utc};
use ciborium::Value;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::{self, sha256_hex};
use crate::db::Db;
use crate::errors::ExchangeError;
use crate::models::api::{
    PasskeyLoginOptions, PasskeyLoginRequest, PasskeyRegisterOptions, PasskeyRegisterRequest,
    PasskeySessionResponse,
};

const CHALLENGE_BYTES: usize = 32;
const USER_HANDLE_BYTES: usize = 32;
const TIMEOUT_MS: i64 = 60_000;
const CLIENT_DATA_MAX: usize = 4096;
const AUTH_DATA_MAX: usize = 16_384;
const CREDENTIAL_ID_MAX: usize = 1023;
const SIGNATURE_MAX: usize = 256;

const FLAG_UP: u8 = 0x01;
const FLAG_AT: u8 = 0x40;
const FLAG_ED: u8 = 0x80;

pub struct RelyingParty {
    pub rp_id: String,
    pub rp_name: String,
    pub origin: String,
}

/// `PASSKEY_RP_ID`, `PASSKEY_RP_NAME`, and `PASSKEY_ORIGIN` are public names, not secrets.
pub fn relying_party() -> RelyingParty {
    RelyingParty {
        rp_id: env_or("PASSKEY_RP_ID", "localhost"),
        rp_name: env_or("PASSKEY_RP_NAME", "Sàn giao dịch"),
        origin: env_or("PASSKEY_ORIGIN", "http://localhost:3000"),
    }
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// Account label for a passkey. It is not an Ethereum address, so EIP-191 recovery cannot name it.
pub fn signing_address_for(user_handle: &[u8]) -> String {
    format!("passkey:{}", hex::encode(user_handle))
}

pub async fn begin_register(db: &Db) -> Result<PasskeyRegisterOptions, ExchangeError> {
    let rp = relying_party();
    let challenge = random_bytes(CHALLENGE_BYTES);
    let user_handle = random_bytes(USER_HANDLE_BYTES);
    db.insert_passkey_challenge(
        &challenge_hash(&challenge),
        "register",
        Some(&user_handle),
        challenge_expiry(),
    )
    .await?;
    Ok(PasskeyRegisterOptions {
        challenge: encode(&challenge),
        rp_id: rp.rp_id,
        rp_name: rp.rp_name.clone(),
        user_id: encode(&user_handle),
        user_name: "passkey".to_string(),
        timeout_ms: TIMEOUT_MS,
    })
}

pub async fn finish_register(
    db: &Db,
    request: &PasskeyRegisterRequest,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> Result<PasskeySessionResponse, ExchangeError> {
    let rp = relying_party();
    let credential_id = decode(&request.credential_id, CREDENTIAL_ID_MAX)?;
    let client_data = decode(&request.client_data_json, CLIENT_DATA_MAX)?;
    let attestation = decode(&request.attestation_object, AUTH_DATA_MAX)?;
    let challenge = parse_client_data(&client_data, "webauthn.create", &rp.origin)?;
    let attested = parse_attestation(&attestation, &rp.rp_id, &credential_id)?;
    let user_handle = db
        .consume_passkey_challenge(&challenge_hash(&challenge), "register")
        .await?
        .ok_or(ExchangeError::BadSignature)?
        .ok_or(ExchangeError::BadSignature)?;
    if user_handle.len() != USER_HANDLE_BYTES {
        return Err(ExchangeError::BadSignature);
    }
    let signing_address = signing_address_for(&user_handle);
    let (account, _) = db.get_or_create_account(&signing_address).await?;
    if let Err(error) = db
        .insert_passkey(
            &credential_id,
            account.id,
            &attested.public_key,
            attested.sign_count,
        )
        .await
    {
        if !duplicate_key(&error) {
            return Err(error);
        }
        return Err(ExchangeError::BadSignature);
    }
    db.audit(
        Some(account.id),
        "passkey_registered",
        ip,
        serde_json::json!({ "credential_sha256": sha256_hex(&credential_id) }),
    )
    .await?;
    issued(db, account.id, signing_address, ip, user_agent).await
}

pub async fn begin_login(db: &Db) -> Result<PasskeyLoginOptions, ExchangeError> {
    let rp = relying_party();
    let challenge = random_bytes(CHALLENGE_BYTES);
    db.insert_passkey_challenge(
        &challenge_hash(&challenge),
        "login",
        None,
        challenge_expiry(),
    )
    .await?;
    Ok(PasskeyLoginOptions {
        challenge: encode(&challenge),
        rp_id: rp.rp_id,
        timeout_ms: TIMEOUT_MS,
    })
}

pub async fn finish_login(
    db: &Db,
    request: &PasskeyLoginRequest,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> Result<PasskeySessionResponse, ExchangeError> {
    let rp = relying_party();
    let credential_id = decode(&request.credential_id, CREDENTIAL_ID_MAX)?;
    let client_data = decode(&request.client_data_json, CLIENT_DATA_MAX)?;
    let authenticator_data = decode(&request.authenticator_data, AUTH_DATA_MAX)?;
    let signature = decode(&request.signature, SIGNATURE_MAX)?;
    let challenge = parse_client_data(&client_data, "webauthn.get", &rp.origin)?;
    let sign_count = parse_assertion_auth_data(&authenticator_data, &rp.rp_id)?;
    let stored = db
        .passkey_by_id(&credential_id)
        .await?
        .ok_or(ExchangeError::BadSignature)?;
    verify_assertion(
        &stored.public_key,
        &authenticator_data,
        &client_data,
        &signature,
    )?;
    if stored.sign_count > 0 && sign_count <= stored.sign_count {
        return Err(ExchangeError::BadSignature);
    }
    db.consume_passkey_challenge(&challenge_hash(&challenge), "login")
        .await?
        .ok_or(ExchangeError::BadSignature)?;
    if sign_count > stored.sign_count
        && !db
            .advance_passkey_counter(&credential_id, stored.sign_count, sign_count)
            .await?
    {
        return Err(ExchangeError::BadSignature);
    }
    let account = match db.get_account(stored.account_id).await {
        Ok(account) => account,
        Err(ExchangeError::Database(sqlx::Error::RowNotFound)) => {
            return Err(ExchangeError::Forbidden)
        }
        Err(error) => return Err(error),
    };
    db.audit(
        Some(account.id),
        "passkey_login",
        ip,
        serde_json::json!({ "credential_sha256": sha256_hex(&credential_id) }),
    )
    .await?;
    issued(db, account.id, account.signing_address, ip, user_agent).await
}

async fn issued(
    db: &Db,
    account_id: Uuid,
    signing_address: String,
    ip: Option<&str>,
    user_agent: Option<&str>,
) -> Result<PasskeySessionResponse, ExchangeError> {
    let session = auth::issue_session(db, account_id, ip, user_agent).await?;
    Ok(PasskeySessionResponse {
        token: session.token,
        account_id: session.account_id,
        expires_at: session.expires_at,
        signing_address,
    })
}

struct Attested {
    public_key: Vec<u8>,
    sign_count: i64,
}

fn parse_attestation(
    attestation_object: &[u8],
    rp_id: &str,
    credential_id: &[u8],
) -> Result<Attested, ExchangeError> {
    let value: Value =
        ciborium::from_reader(attestation_object).map_err(|_| ExchangeError::BadSignature)?;
    let map = value.as_map().ok_or(ExchangeError::BadSignature)?;
    let fmt = text_get(map, "fmt")
        .and_then(Value::as_text)
        .ok_or(ExchangeError::BadSignature)?;
    if fmt != "none" {
        return Err(ExchangeError::BadSignature);
    }
    let auth_data = text_get(map, "authData")
        .and_then(Value::as_bytes)
        .ok_or(ExchangeError::BadSignature)?;
    if auth_data.len() < 37 + 18 || auth_data.len() > AUTH_DATA_MAX {
        return Err(ExchangeError::BadSignature);
    }
    if !rp_matches(auth_data, rp_id) {
        return Err(ExchangeError::BadSignature);
    }
    let flags = auth_data[32];
    if flags & FLAG_UP == 0 || flags & FLAG_AT == 0 || flags & FLAG_ED != 0 {
        return Err(ExchangeError::BadSignature);
    }
    let sign_count = u32::from_be_bytes(auth_data[33..37].try_into().expect("4 bytes")) as i64;
    let cred_len = u16::from_be_bytes(auth_data[53..55].try_into().expect("2 bytes")) as usize;
    let cred_start: usize = 55;
    let cred_end = cred_start
        .checked_add(cred_len)
        .ok_or(ExchangeError::BadSignature)?;
    if cred_end > auth_data.len() || &auth_data[cred_start..cred_end] != credential_id {
        return Err(ExchangeError::BadSignature);
    }
    let public_key = cose_p256(&auth_data[cred_end..])?;
    Ok(Attested {
        public_key,
        sign_count,
    })
}

fn parse_assertion_auth_data(auth_data: &[u8], rp_id: &str) -> Result<i64, ExchangeError> {
    if auth_data.len() < 37 || auth_data.len() > AUTH_DATA_MAX {
        return Err(ExchangeError::BadSignature);
    }
    if !rp_matches(auth_data, rp_id) {
        return Err(ExchangeError::BadSignature);
    }
    if auth_data[32] & FLAG_UP == 0 {
        return Err(ExchangeError::BadSignature);
    }
    Ok(u32::from_be_bytes(auth_data[33..37].try_into().expect("4 bytes")) as i64)
}

fn verify_assertion(
    public_key: &[u8],
    authenticator_data: &[u8],
    client_data: &[u8],
    signature: &[u8],
) -> Result<(), ExchangeError> {
    let key = VerifyingKey::from_sec1_bytes(public_key).map_err(|_| ExchangeError::BadSignature)?;
    let sig = Signature::from_der(signature).map_err(|_| ExchangeError::BadSignature)?;
    let mut message = authenticator_data.to_vec();
    message.extend(Sha256::digest(client_data));
    key.verify(&message, &sig)
        .map_err(|_| ExchangeError::BadSignature)
}

fn cose_p256(bytes: &[u8]) -> Result<Vec<u8>, ExchangeError> {
    let value: Value = ciborium::from_reader(bytes).map_err(|_| ExchangeError::BadSignature)?;
    let map = value.as_map().ok_or(ExchangeError::BadSignature)?;
    if int_get(map, 1) != Some(2) || int_get(map, 3) != Some(-7) || int_get(map, -1) != Some(1) {
        return Err(ExchangeError::BadSignature);
    }
    let x = int_bytes(map, -2)?;
    let y = int_bytes(map, -3)?;
    if x.len() != 32 || y.len() != 32 {
        return Err(ExchangeError::BadSignature);
    }
    let mut public_key = Vec::with_capacity(65);
    public_key.push(0x04);
    public_key.extend(x);
    public_key.extend(y);
    Ok(public_key)
}

fn parse_client_data(
    bytes: &[u8],
    expected_type: &str,
    origin: &str,
) -> Result<Vec<u8>, ExchangeError> {
    if bytes.len() > CLIENT_DATA_MAX {
        return Err(ExchangeError::BadSignature);
    }
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| ExchangeError::BadSignature)?;
    if value.get("type").and_then(|item| item.as_str()) != Some(expected_type) {
        return Err(ExchangeError::BadSignature);
    }
    if value.get("origin").and_then(|item| item.as_str()) != Some(origin) {
        return Err(ExchangeError::BadSignature);
    }
    if value.get("crossOrigin").and_then(|item| item.as_bool()) == Some(true) {
        return Err(ExchangeError::BadSignature);
    }
    let challenge = value
        .get("challenge")
        .and_then(|item| item.as_str())
        .ok_or(ExchangeError::BadSignature)?;
    let raw = decode(challenge, CHALLENGE_BYTES)?;
    if raw.len() != CHALLENGE_BYTES {
        return Err(ExchangeError::BadSignature);
    }
    Ok(raw)
}

fn text_get<'a>(map: &'a [(Value, Value)], key: &str) -> Option<&'a Value> {
    map.iter()
        .find(|(candidate, _)| candidate.as_text() == Some(key))
        .map(|(_, value)| value)
}

fn int_get(map: &[(Value, Value)], key: i64) -> Option<i64> {
    map.iter()
        .find(|(candidate, _)| value_i64(candidate) == Some(key))
        .and_then(|(_, value)| value_i64(value))
}

fn int_bytes<'a>(map: &'a [(Value, Value)], key: i64) -> Result<&'a [u8], ExchangeError> {
    map.iter()
        .find(|(candidate, _)| value_i64(candidate) == Some(key))
        .and_then(|(_, value)| value.as_bytes().map(Vec::as_slice))
        .ok_or(ExchangeError::BadSignature)
}

fn value_i64(value: &Value) -> Option<i64> {
    let integer = value.as_integer()?;
    i64::try_from(i128::from(integer)).ok()
}

fn challenge_hash(challenge: &[u8]) -> [u8; 32] {
    Sha256::digest(challenge).into()
}

fn rp_matches(auth_data: &[u8], rp_id: &str) -> bool {
    let hash: [u8; 32] = Sha256::digest(rp_id.as_bytes()).into();
    auth_data.len() >= 32 && hash[..] == auth_data[..32]
}

fn challenge_expiry() -> DateTime<Utc> {
    Utc::now() + chrono::Duration::minutes(5)
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; len];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut bytes);
    bytes
}

fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn decode(value: &str, max: usize) -> Result<Vec<u8>, ExchangeError> {
    if value.len() > max.saturating_mul(2).saturating_add(8) {
        return Err(ExchangeError::BadSignature);
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(value)
        .or_else(|_| URL_SAFE.decode(value))
        .map_err(|_| ExchangeError::BadSignature)?;
    if bytes.is_empty() || bytes.len() > max {
        return Err(ExchangeError::BadSignature);
    }
    Ok(bytes)
}

fn duplicate_key(error: &ExchangeError) -> bool {
    match error {
        ExchangeError::Database(sqlx::Error::Database(db)) => db.code().as_deref() == Some("23505"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::SigningKey;

    #[test]
    fn passkey_address_is_not_an_ethereum_address() {
        let address = signing_address_for(&[7u8; 32]);
        assert!(address.starts_with("passkey:"));
        assert!(!address.starts_with("0x"));
    }

    #[test]
    fn assertion_rejects_a_flipped_signature_byte() {
        let key = SigningKey::random(&mut rand::thread_rng());
        let point = key.verifying_key().to_encoded_point(false);
        let auth_data = assertion_auth_data("localhost", 1);
        let client_data =
            br#"{"type":"webauthn.get","challenge":"abc","origin":"http://localhost:3000"}"#;
        let mut message = auth_data.clone();
        message.extend(Sha256::digest(client_data));
        let signature: Signature = key.sign(&message);
        let mut der = signature.to_der().as_bytes().to_vec();
        let last = der.len() - 1;
        der[last] ^= 0x01;
        let error = verify_assertion(point.as_bytes(), &auth_data, client_data, &der);
        assert!(error.is_err());
    }

    #[test]
    fn customer_frontend_does_not_import_turnkey() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontend");
        let mut pending = vec![root.join("src")];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                assert!(
                    !text.contains("@turnkey"),
                    "turnkey import remains in {}",
                    path.display()
                );
            }
        }
        let package = std::fs::read_to_string(root.join("package.json")).unwrap();
        assert!(!package.contains("@turnkey"));
    }

    fn assertion_auth_data(rp_id: &str, sign_count: u32) -> Vec<u8> {
        let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
        data.push(FLAG_UP);
        data.extend(sign_count.to_be_bytes());
        data
    }
}
