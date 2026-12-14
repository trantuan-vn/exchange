use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{ConnectInfo, FromRequest, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use hmac::{Hmac, Mac};
use k256::ecdsa::{RecoveryId, Signature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use sha3::Keccak256;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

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
    let address = signing_address.to_ascii_lowercase();
    if venue::is_internal() {
        format!("exchange.command.v1\n{address}\n{command_id}\n{issued_at}\n{nonce}\n{digest}")
    } else {
        format!(
            "exchange.command.v2\n{}\n{address}\n{command_id}\n{issued_at}\n{nonce}\n{digest}",
            venue::id()
        )
    }
}

fn command_message_v1(
    signing_address: &str,
    command_id: &str,
    issued_at: i64,
    nonce: &str,
    payload_without_signature: &serde_json::Value,
) -> String {
    let digest = sha256_hex(canonical_json(payload_without_signature).as_bytes());
    format!(
        "exchange.command.v1\n{}\n{command_id}\n{issued_at}\n{nonce}\n{digest}",
        signing_address.to_ascii_lowercase()
    )
}

pub fn session_message(signing_address: &str, nonce: &str, issued_at: i64) -> String {
    let address = signing_address.to_ascii_lowercase();
    if venue::is_internal() {
        format!("exchange.session.v1\n{address}\n{nonce}\n{issued_at}")
    } else {
        format!(
            "exchange.session.v2\n{}\n{address}\n{nonce}\n{issued_at}",
            venue::id()
        )
    }
}

fn session_message_v1(signing_address: &str, nonce: &str, issued_at: i64) -> String {
    format!(
        "exchange.session.v1\n{}\n{nonce}\n{issued_at}",
        signing_address.to_ascii_lowercase()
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
    if !venue::is_internal() {
        if let Some(claimed) = request.venue_id.as_deref() {
            if claimed != venue::id() {
                crate::metrics::inc_venue_mismatch();
                return Err(ExchangeError::VenueMismatch);
            }
        }
    }
    fresh(request.issued_at)?;
    let message = session_message(&request.signing_address, &request.nonce, request.issued_at);
    let recovered = match recover_address(&message, &request.signature) {
        Ok(recovered) => recovered,
        Err(_) if !venue::is_internal() => {
            let v1 =
                session_message_v1(&request.signing_address, &request.nonce, request.issued_at);
            if recover_address(&v1, &request.signature)
                .ok()
                .is_some_and(|found| found.eq_ignore_ascii_case(request.signing_address.trim()))
            {
                return Err(ExchangeError::SessionVersion);
            }
            return Err(ExchangeError::BadSignature);
        }
        Err(error) => return Err(error),
    };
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
        crate::metrics::inc_venue_mismatch();
        return Err(ExchangeError::VenueMismatch);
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
        if !venue::is_internal() {
            if let Some(claimed) = body.get("venue_id").and_then(|value| value.as_str()) {
                if claimed != venue::id() {
                    crate::metrics::inc_venue_mismatch();
                    return Err(ExchangeError::VenueMismatch);
                }
            }
        }
        fresh(issued_at)?;
        let mut payload = body.clone();
        if let Some(object) = payload.as_object_mut() {
            object.remove("signature");
            if !venue::is_internal() {
                object.remove("venue_id");
            }
        }
        let message = command_message(signing_address, command_id, issued_at, nonce, &payload);
        let recovered = match recover_address(&message, signature) {
            Ok(recovered) => recovered,
            Err(_) if !venue::is_internal() => {
                let v1 =
                    command_message_v1(signing_address, command_id, issued_at, nonce, &payload);
                if recover_address(&v1, signature)
                    .ok()
                    .is_some_and(|found| found.eq_ignore_ascii_case(signing_address))
                {
                    return Err(ExchangeError::SessionVersion);
                }
                return Err(ExchangeError::BadSignature);
            }
            Err(error) => return Err(error),
        };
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
                if signed_account.kind == "house" || bearer_account.kind == "house" {
                    return Err(ExchangeError::HouseSession);
                }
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

/// Original request bytes. The type name is not `Bytes`, so the OpenAPI macro keeps
/// the documented JSON `request_body` and still lets handlers hash the raw payload.
pub struct RawBody(pub Bytes);

impl<S: Send + Sync> FromRequest<S> for RawBody {
    type Rejection = axum::extract::rejection::BytesRejection;

    async fn from_request(
        req: axum::extract::Request,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        Ok(RawBody(Bytes::from_request(req, &()).await?))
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

const API_WINDOW: Duration = Duration::from_secs(10);
pub const API_RECV_WINDOW_DEFAULT_MS: u64 = 5_000;
pub const API_RECV_WINDOW_MAX_MS: u64 = 60_000;
pub const WS_RECV_WINDOW_MS: i64 = 5_000;
const RATE_READ: u8 = 1;
const RATE_TRADE: u8 = 2;

/// What the presented key is allowed to do on this route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiKeyUse {
    Read,
    Trade,
    /// Withdrawal and transfer routes. A valid key is still `API_KEY_SCOPE`.
    Denied,
}

pub struct ApiKeyRequest<'a> {
    pub headers: &'a HeaderMap,
    pub method: &'a str,
    pub path_and_query: &'a str,
    pub body: &'a [u8],
    pub peer: Option<IpAddr>,
    pub use_kind: ApiKeyUse,
    /// When the body names an account, it must be the key's account.
    pub claimed_account: Option<Uuid>,
    /// Replay of this id is not a new order and is not counted again.
    pub command_id: Option<&'a str>,
}

/// Sliding 10 second counters, one per key and route class.
#[derive(Clone)]
pub struct ApiKeyLimiter {
    hits: Arc<Mutex<HashMap<(String, u8), VecDeque<Instant>>>>,
    commands: Arc<Mutex<HashSet<(String, String)>>>,
    degraded: Arc<AtomicBool>,
    safe: u32,
    redis: Option<redis::aio::ConnectionManager>,
}

impl Default for ApiKeyLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl ApiKeyLimiter {
    pub fn new() -> Self {
        Self {
            hits: Arc::new(Mutex::new(HashMap::new())),
            commands: Arc::new(Mutex::new(HashSet::new())),
            degraded: Arc::new(AtomicBool::new(false)),
            safe: safe_rate(),
            redis: None,
        }
    }

    /// Redis is down: admit only up to `safe` hits in the window.
    pub fn degraded(safe: u32) -> Self {
        let mut limiter = Self::new();
        limiter.degraded = Arc::new(AtomicBool::new(true));
        limiter.safe = safe.max(1);
        limiter
    }

    pub async fn from_env() -> Self {
        let mut limiter = Self::new();
        let Ok(url) = std::env::var("REDIS_URL") else {
            return limiter;
        };
        let url = url.trim();
        if url.is_empty() {
            return limiter;
        }
        let client = match redis::Client::open(url) {
            Ok(client) => client,
            Err(error) => {
                log::warn!("api key limiter: redis url rejected: {error}");
                limiter.degraded.store(true, Ordering::Relaxed);
                return limiter;
            }
        };
        match tokio::time::timeout(
            Duration::from_secs(2),
            redis::aio::ConnectionManager::new(client),
        )
        .await
        {
            Ok(Ok(manager)) => {
                limiter.redis = Some(manager);
                limiter
            }
            _ => {
                log::warn!("api key limiter: redis unavailable, using the safe limit");
                limiter.degraded.store(true, Ordering::Relaxed);
                limiter
            }
        }
    }

    /// `Some(retry_after_secs)` when `key_id` is already at `limit` in the window.
    pub fn hit(&self, key_id: &str, kind: u8, limit: u32) -> Option<u64> {
        let mut map = self.hits.lock().unwrap_or_else(|error| error.into_inner());
        let now = Instant::now();
        map.retain(|_, times| {
            while times
                .front()
                .is_some_and(|at| now.duration_since(*at) >= API_WINDOW)
            {
                times.pop_front();
            }
            !times.is_empty()
        });
        let times = map.entry((key_id.to_string(), kind)).or_default();
        if times.len() as u32 >= limit {
            let oldest = times.front().copied().unwrap_or(now);
            let wait = API_WINDOW.saturating_sub(now.duration_since(oldest));
            return Some((wait.as_secs_f64().ceil() as u64).max(1));
        }
        times.push_back(now);
        None
    }

    /// Shared window when Redis is up. A repeated `command_id` is not a new hit.
    /// Redis errors tighten the limit instead of opening it.
    pub async fn admit(
        &self,
        key_id: &str,
        kind: u8,
        limit: u32,
        command_id: Option<&str>,
    ) -> Option<u64> {
        if let Some(id) = command_id {
            let seen = self
                .commands
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if seen.contains(&(key_id.to_string(), id.to_string())) {
                return None;
            }
        }
        if let Some(redis) = self.redis.clone() {
            if !self.degraded.load(Ordering::Relaxed) {
                match redis_admit(redis, key_id, kind, limit, command_id).await {
                    Ok(decision) => {
                        if decision.is_none() {
                            self.remember_command(key_id, command_id);
                        }
                        return decision;
                    }
                    Err(error) => {
                        log::warn!("api key limiter: redis failed: {error}");
                        self.degraded.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        let limit = if self.degraded.load(Ordering::Relaxed) {
            limit.min(self.safe)
        } else {
            limit
        };
        let decision = self.hit(key_id, kind, limit);
        if decision.is_none() {
            self.remember_command(key_id, command_id);
        }
        decision
    }

    fn remember_command(&self, key_id: &str, command_id: Option<&str>) {
        let Some(id) = command_id else {
            return;
        };
        self.commands
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert((key_id.to_string(), id.to_string()));
    }
}

fn safe_rate() -> u32 {
    std::env::var("RATE_SAFE_LIMIT")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(2)
}

async fn redis_admit(
    mut conn: redis::aio::ConnectionManager,
    key_id: &str,
    kind: u8,
    limit: u32,
    command_id: Option<&str>,
) -> redis::RedisResult<Option<u64>> {
    if let Some(id) = command_id {
        let exists: bool = redis::cmd("EXISTS")
            .arg(format!("rlcmd:{key_id}:{id}"))
            .query_async(&mut conn)
            .await?;
        if exists {
            return Ok(None);
        }
    }
    let key = format!("rl:{key_id}:{kind}");
    let count: i64 = redis::cmd("INCR").arg(&key).query_async(&mut conn).await?;
    if count == 1 {
        let _: () = redis::cmd("PEXPIRE")
            .arg(&key)
            .arg(10_000_i64)
            .query_async(&mut conn)
            .await?;
    }
    if count > i64::from(limit) {
        let _: i64 = redis::cmd("DECR").arg(&key).query_async(&mut conn).await?;
        return Ok(Some(1));
    }
    if let Some(id) = command_id {
        let _: () = redis::cmd("SET")
            .arg(format!("rlcmd:{key_id}:{id}"))
            .arg("1")
            .arg("EX")
            .arg(10_i64)
            .query_async(&mut conn)
            .await?;
    }
    Ok(None)
}

pub fn path_and_query(uri: &axum::http::Uri) -> &str {
    uri.path_and_query()
        .map(|value| value.as_str())
        .unwrap_or(uri.path())
}

pub fn api_key_attempt(headers: &HeaderMap) -> bool {
    [
        "x-api-key",
        "x-api-timestamp",
        "x-api-recv-window",
        "x-api-sign",
    ]
    .iter()
    .any(|name| headers.contains_key(*name))
}

pub fn api_signing_string(
    key_id: &str,
    timestamp_ms: i64,
    recv_window_ms: u64,
    method: &str,
    path_and_query: &str,
    body: &[u8],
) -> String {
    format!(
        "exchange.api.v1\n{key_id}\n{timestamp_ms}\n{recv_window_ms}\n{}\n{path_and_query}\n{}",
        method.to_ascii_uppercase(),
        sha256_hex(body)
    )
}

pub fn ws_signing_string(key_id: &str, timestamp_ms: i64) -> String {
    format!("exchange.ws.v1\n{key_id}\n{timestamp_ms}")
}

pub fn api_sign(secret: &[u8], message: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC accepts a 32 byte key");
    mac.update(message.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn wipe(bytes: &mut [u8]) {
    // Volatile stores keep the compiler from deleting the zeroing of key bytes.
    for byte in bytes {
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

pub fn normalize_cidrs(values: &[String]) -> Result<Vec<String>, ExchangeError> {
    let mut allowlist = Vec::with_capacity(values.len());
    for value in values {
        let cidr = value.trim();
        if !valid_cidr(cidr) {
            return Err(ExchangeError::InvalidParameter {
                message: "invalid CIDR".to_string(),
            });
        }
        allowlist.push(cidr.to_string());
    }
    Ok(allowlist)
}

fn valid_cidr(value: &str) -> bool {
    let Some((addr, prefix)) = value.split_once('/') else {
        return false;
    };
    let Ok(ip) = addr.parse::<IpAddr>() else {
        return false;
    };
    let Ok(bits) = prefix.parse::<u32>() else {
        return false;
    };
    match ip {
        IpAddr::V4(_) => bits <= 32,
        IpAddr::V6(v6) => v6.to_ipv4_mapped().is_none() && bits <= 128,
    }
}

/// Empty allowlist accepts every address. A non-empty list must contain `ip`.
pub fn ip_allowed(ip: Option<&str>, allowlist: &[String]) -> bool {
    if allowlist.is_empty() {
        return true;
    }
    let Some(ip) = ip.and_then(|value| value.parse::<IpAddr>().ok()) else {
        return false;
    };
    allowlist.iter().any(|cidr| ip_in_cidr(ip, cidr))
}

fn ip_in_cidr(ip: IpAddr, cidr: &str) -> bool {
    let Some((addr, prefix)) = cidr.split_once('/') else {
        return false;
    };
    let Ok(network) = addr.parse::<IpAddr>() else {
        return false;
    };
    let Ok(bits) = prefix.parse::<u32>() else {
        return false;
    };
    let Some((ip_bits, width)) = host_bits(ip) else {
        return false;
    };
    let Some((net_bits, net_width)) = host_bits(network) else {
        return false;
    };
    if width != net_width || bits > width {
        return false;
    }
    masked(ip_bits, width, bits) == masked(net_bits, width, bits)
}

fn host_bits(ip: IpAddr) -> Option<(u128, u32)> {
    match ip {
        IpAddr::V4(v4) => Some((u32::from(v4) as u128, 32)),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => Some((u32::from(v4) as u128, 32)),
            None => Some((u128::from(v6), 128)),
        },
    }
}

fn masked(value: u128, width: u32, bits: u32) -> u128 {
    if bits == 0 {
        return 0;
    }
    let shift = width - bits;
    let mask = (u128::MAX >> (128 - width)) << shift;
    value & mask
}

fn mac_matches(secret: &[u8], message: &str, signature_hex: &str) -> bool {
    let Ok(presented) = hex::decode(signature_hex.trim()) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret) else {
        return false;
    };
    mac.update(message.as_bytes());
    mac.verify_slice(&presented).is_ok()
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

fn read_window(headers: &HeaderMap) -> Result<(i64, u64), ExchangeError> {
    let timestamp = header(headers, "x-api-timestamp")
        .and_then(|value| value.parse::<i64>().ok())
        .ok_or(ExchangeError::Timestamp)?;
    let recv_window = match header(headers, "x-api-recv-window") {
        None => API_RECV_WINDOW_DEFAULT_MS,
        Some(value) => {
            let parsed = value
                .parse::<u64>()
                .map_err(|_| ExchangeError::InvalidParameter {
                    message: "invalid recv window".to_string(),
                })?;
            if !(1..=API_RECV_WINDOW_MAX_MS).contains(&parsed) {
                return Err(ExchangeError::InvalidParameter {
                    message: "invalid recv window".to_string(),
                });
            }
            parsed
        }
    };
    Ok((timestamp, recv_window))
}

fn non_negative(value: i32) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

async fn note(
    db: &crate::db::Db,
    row: &crate::db::api_keys::ApiKeyRecord,
    ip: Option<&str>,
    route: &str,
    result: &str,
    touch: bool,
) {
    if let Err(error) = db
        .record_api_key_use(
            row.id,
            &row.key_id,
            row.account_id,
            ip,
            route,
            result,
            touch,
        )
        .await
    {
        log::error!("api_key_event failed: {}", error.error_code());
    }
}

async fn deny(
    db: &crate::db::Db,
    row: &crate::db::api_keys::ApiKeyRecord,
    ip: Option<&str>,
    route: &str,
    error: ExchangeError,
) -> ExchangeError {
    note(db, row, ip, route, &error.error_code(), false).await;
    error
}

/// `exk.{venue}.{64 hex}` presented as the whole `X-Api-Key` value.
async fn authenticate_book_key(
    db: &crate::db::Db,
    limiter: &ApiKeyLimiter,
    request: ApiKeyRequest<'_>,
    presented: &str,
) -> Result<Account, ExchangeError> {
    let mut parts = presented.split('.');
    let kind = parts.next();
    let book = parts.next().unwrap_or("");
    let hex_part = parts.next().unwrap_or("");
    if kind != Some("exk") || parts.next().is_some() || hex_part.len() != 64 {
        return Err(ExchangeError::Unauthenticated);
    }
    if book != venue::id() {
        crate::metrics::inc_venue_mismatch();
        return Err(ExchangeError::VenueMismatch);
    }
    let digest = Sha256::digest(presented.as_bytes());
    let Some(row) = db.find_api_key_by_hash(digest.as_slice()).await? else {
        return Err(ExchangeError::Unauthenticated);
    };
    if row.revoked_at.is_some() {
        return Err(ExchangeError::Unauthenticated);
    }
    if let Some(token) = bearer(request.headers) {
        let session = db
            .account_for_session_token(&sha256_bytes(&token))
            .await?
            .ok_or(ExchangeError::Unauthenticated)?;
        if session.id != row.account_id {
            return Err(ExchangeError::Forbidden);
        }
    }
    if request
        .claimed_account
        .is_some_and(|claimed| claimed != row.account_id)
    {
        return Err(ExchangeError::Forbidden);
    }
    let scope_error = match request.use_kind {
        ApiKeyUse::Read if !row.can_read => Some(ExchangeError::ApiKeyScope),
        ApiKeyUse::Trade if !row.can_trade => Some(ExchangeError::ApiKeyScope),
        ApiKeyUse::Denied => Some(ExchangeError::ApiKeyScope),
        _ => None,
    };
    if let Some(error) = scope_error {
        return Err(error);
    }
    let (read_limit, trade_limit) = db.api_key_rate_caps(row.account_id).await?;
    let (kind, limit) = match request.use_kind {
        ApiKeyUse::Read => (RATE_READ, non_negative(read_limit)),
        ApiKeyUse::Trade => (RATE_TRADE, non_negative(trade_limit)),
        ApiKeyUse::Denied => return Err(ExchangeError::ApiKeyScope),
    };
    if let Some(retry) = limiter
        .admit(&row.key_id, kind, limit, request.command_id)
        .await
    {
        return Err(ExchangeError::RateLimit {
            retry_after_secs: retry,
        });
    }
    let _ = db
        .record_api_key_use(
            row.id,
            &row.key_id,
            row.account_id,
            None,
            "book-key",
            "ok",
            true,
        )
        .await;
    same_venue(db.get_account(row.account_id).await?)
}

/// HMAC API key on `POST /api/trade`, `/api/user`, `/api/candles`, and `/api/info`.
pub async fn authenticate_api_key(
    db: &crate::db::Db,
    limiter: &ApiKeyLimiter,
    request: ApiKeyRequest<'_>,
) -> Result<Account, ExchangeError> {
    let presented = header(request.headers, "x-api-key").unwrap_or("");
    if presented.starts_with("exk.") {
        return authenticate_book_key(db, limiter, request, presented).await;
    }
    let key_id = presented;
    if key_id.is_empty() {
        return Err(ExchangeError::ApiKeyRevoked);
    }
    let Some(row) = db.find_api_key(key_id).await? else {
        return Err(ExchangeError::ApiKeyRevoked);
    };
    let route = format!(
        "{} {}",
        request.method.to_ascii_uppercase(),
        request.path_and_query
    );
    let ip = resolve_client_ip(request.headers, request.peer);
    if row.revoked_at.is_some() {
        return Err(deny(
            db,
            &row,
            ip.as_deref(),
            &route,
            ExchangeError::ApiKeyRevoked,
        )
        .await);
    }
    let (timestamp, recv_window) = match read_window(request.headers) {
        Ok(window) => window,
        Err(error) => return Err(deny(db, &row, ip.as_deref(), &route, error).await),
    };
    let now = Utc::now().timestamp_millis();
    if now.abs_diff(timestamp) > recv_window {
        return Err(deny(db, &row, ip.as_deref(), &route, ExchangeError::Timestamp).await);
    }
    let message = api_signing_string(
        &row.key_id,
        timestamp,
        recv_window,
        request.method,
        request.path_and_query,
        request.body,
    );
    let signature = header(request.headers, "x-api-sign").unwrap_or("");
    let mut opened = match crate::kyc::crypto::PiiKeys::from_env()?.open(&row.secret_ciphertext) {
        Ok(bytes) => bytes,
        Err(error) => return Err(deny(db, &row, ip.as_deref(), &route, error).await),
    };
    let signed = mac_matches(&opened, &message, signature);
    wipe(&mut opened);
    if !signed {
        return Err(deny(
            db,
            &row,
            ip.as_deref(),
            &route,
            ExchangeError::ApiKeyRevoked,
        )
        .await);
    }
    if !ip_allowed(ip.as_deref(), &row.ip_allowlist) {
        return Err(deny(db, &row, ip.as_deref(), &route, ExchangeError::ApiKeyIp).await);
    }
    if bearer(request.headers).is_some() {
        match account_from_bearer(db, request.headers).await {
            Ok(session) if session.id == row.account_id => {}
            Ok(_) => {
                return Err(deny(db, &row, ip.as_deref(), &route, ExchangeError::Forbidden).await);
            }
            Err(error) => return Err(deny(db, &row, ip.as_deref(), &route, error).await),
        }
    }
    if request
        .claimed_account
        .is_some_and(|claimed| claimed != row.account_id)
    {
        return Err(deny(db, &row, ip.as_deref(), &route, ExchangeError::Forbidden).await);
    }
    let scope_error = match request.use_kind {
        ApiKeyUse::Read if !row.can_read => Some(ExchangeError::ApiKeyScope),
        ApiKeyUse::Trade if !row.can_trade => Some(ExchangeError::ApiKeyScope),
        ApiKeyUse::Denied => Some(ExchangeError::ApiKeyScope),
        _ => None,
    };
    if let Some(error) = scope_error {
        return Err(deny(db, &row, ip.as_deref(), &route, error).await);
    }
    let (read_limit, trade_limit) = match db.api_key_rate_caps(row.account_id).await {
        Ok(caps) => caps,
        Err(error) => return Err(deny(db, &row, ip.as_deref(), &route, error).await),
    };
    let (kind, limit) = match request.use_kind {
        ApiKeyUse::Trade => (RATE_TRADE, trade_limit),
        _ => (RATE_READ, read_limit),
    };
    if let Some(retry_after_secs) = limiter
        .admit(
            &row.key_id,
            kind,
            non_negative(limit),
            request.command_id,
        )
        .await
    {
        return Err(deny(
            db,
            &row,
            ip.as_deref(),
            &route,
            ExchangeError::RateLimit { retry_after_secs },
        )
        .await);
    }
    let account = same_venue(db.get_account(row.account_id).await?)?;
    db.record_api_key_use(
        row.id,
        &row.key_id,
        row.account_id,
        ip.as_deref(),
        &route,
        "ok",
        true,
    )
    .await?;
    Ok(account)
}

/// WebSocket `auth_api`. Fixed receive window of 5000 ms. Requires `can_read`.
pub async fn authenticate_ws_api_key(
    db: &crate::db::Db,
    key_id: &str,
    timestamp: i64,
    signature: &str,
    client_ip: Option<&str>,
) -> Result<Account, ExchangeError> {
    let Some(row) = db.find_api_key(key_id).await? else {
        return Err(ExchangeError::ApiKeyRevoked);
    };
    const ROUTE: &str = "GET /ws";
    if row.revoked_at.is_some() {
        return Err(deny(db, &row, client_ip, ROUTE, ExchangeError::ApiKeyRevoked).await);
    }
    if Utc::now().timestamp_millis().abs_diff(timestamp) > WS_RECV_WINDOW_MS as u64 {
        return Err(deny(db, &row, client_ip, ROUTE, ExchangeError::Timestamp).await);
    }
    let message = ws_signing_string(&row.key_id, timestamp);
    let mut opened = match crate::kyc::crypto::PiiKeys::from_env()?.open(&row.secret_ciphertext) {
        Ok(bytes) => bytes,
        Err(error) => return Err(deny(db, &row, client_ip, ROUTE, error).await),
    };
    let signed = mac_matches(&opened, &message, signature);
    wipe(&mut opened);
    if !signed {
        return Err(deny(db, &row, client_ip, ROUTE, ExchangeError::ApiKeyRevoked).await);
    }
    if !ip_allowed(client_ip, &row.ip_allowlist) {
        return Err(deny(db, &row, client_ip, ROUTE, ExchangeError::ApiKeyIp).await);
    }
    if !row.can_read {
        return Err(deny(db, &row, client_ip, ROUTE, ExchangeError::ApiKeyScope).await);
    }
    let account = same_venue(db.get_account(row.account_id).await?)?;
    db.record_api_key_use(
        row.id,
        &row.key_id,
        row.account_id,
        client_ip,
        ROUTE,
        "ok",
        true,
    )
    .await?;
    Ok(account)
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

    #[test]
    fn api_signing_string_is_one_field_per_line() {
        let body = br#"{"a":1}"#;
        let message = api_signing_string(
            "exk_0123456789abcdef",
            1_700_000_000_000,
            5_000,
            "post",
            "/api/trade",
            body,
        );
        let digest = sha256_hex(body);
        assert_eq!(
            message,
            format!(
                "exchange.api.v1\nexk_0123456789abcdef\n1700000000000\n5000\nPOST\n/api/trade\n{digest}"
            )
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn api_sign_uses_raw_key_bytes() {
        let secret = [7u8; 32];
        let message = ws_signing_string("exk_0123456789abcdef", 5);
        let signature = api_sign(&secret, &message);
        assert!(mac_matches(&secret, &message, &signature));
        assert!(!mac_matches(
            &secret,
            &message,
            &api_sign(b"not-the-key", &message)
        ));
        let hex_key = hex::encode(secret);
        assert!(!mac_matches(hex_key.as_bytes(), &message, &signature));
    }

    #[test]
    fn ip_allowlist_matches_prefix() {
        assert!(ip_allowed(None, &[]));
        assert!(ip_allowed(Some("127.0.0.1"), &["127.0.0.1/32".to_string()]));
        assert!(!ip_allowed(
            Some("127.0.0.2"),
            &["127.0.0.1/32".to_string()]
        ));
        assert!(ip_allowed(Some("10.1.2.3"), &["10.0.0.0/8".to_string()]));
        assert!(!ip_allowed(Some("11.0.0.1"), &["10.0.0.0/8".to_string()]));
        assert!(!ip_allowed(None, &["127.0.0.1/32".to_string()]));
        assert!(normalize_cidrs(&[" 10.0.0.0/8 ".to_string()]).is_ok());
        assert!(normalize_cidrs(&["10.0.0.1".to_string()]).is_err());
    }

    #[test]
    fn limiter_blocks_the_third_hit_in_the_window() {
        let limiter = ApiKeyLimiter::new();
        assert!(limiter.hit("exk_a", RATE_TRADE, 2).is_none());
        assert!(limiter.hit("exk_a", RATE_TRADE, 2).is_none());
        let retry = limiter.hit("exk_a", RATE_TRADE, 2).expect("limited");
        assert!(retry >= 1);
        assert!(limiter.hit("exk_a", RATE_READ, 2).is_none());
    }
}
