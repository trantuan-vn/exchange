//! Private HTTP between the signer and the coordinator, and between the coordinator and
//! participants. The signer never receives a participant URL.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use uuid::Uuid;

use super::ceremony;
use super::cluster::{self, Hold, Runtime};
use super::threshold::{self, ParticipantNode};
use crate::custody::adapter::envelope::Envelope;
use crate::custody::signer::{HotSigner, SignKind, SigningRequest};
use crate::errors::{ExchangeError, Result};

#[derive(Clone)]
pub struct Peer {
    pub index: u8,
    pub url: String,
}

pub struct Coordinator {
    pub runtime: Runtime,
    pub public_key: Vec<u8>,
    pub peers: Vec<Peer>,
    pub client_token: String,
    pub peer_token: String,
    pub http: reqwest::Client,
    pub state_path: Option<std::path::PathBuf>,
    pub audit_path: Option<std::path::PathBuf>,
    pub book: Option<super::book::LiveBook>,
}

pub struct MpcSigner {
    url: String,
    token: String,
    public_key: Vec<u8>,
    http: reqwest::Client,
}

impl std::fmt::Debug for MpcSigner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MpcSigner")
            .field("url", &self.url)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl MpcSigner {
    pub fn connect(
        url: &str,
        token: &str,
        public_key: Vec<u8>,
    ) -> std::result::Result<Self, String> {
        super::require_private_url(url)?;
        if token.len() < 32 || public_key.is_empty() {
            return Err("mpc client is missing its token or public key".to_string());
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            url: url.trim_end_matches('/').to_string(),
            token: token.to_string(),
            public_key,
            http,
        })
    }

    pub fn public_key(&self) -> &[u8] {
        &self.public_key
    }

    async fn request(&self, request: &SigningRequest) -> Result<(Vec<u8>, Vec<u8>)> {
        let timeout = if Envelope::is_envelope(&request.body) {
            90
        } else {
            8
        };
        let response = self
            .http
            .post(format!("{}/v1/sign", self.url))
            .timeout(Duration::from_secs(timeout))
            .bearer_auth(&self.token)
            .json(&WireSign::from_request(request))
            .send()
            .await
            .map_err(|_| ExchangeError::MpcUnavailable)?;
        if !response.status().is_success() {
            let body = response.text().await.unwrap_or_default();
            let reason = if body.contains("\"quorum\"") {
                "quorum"
            } else {
                "held"
            };
            log::warn!("mpc coordinator refused reason={reason}");
            return Err(ExchangeError::MpcUnavailable);
        }
        let signed: SignOk = response
            .json()
            .await
            .map_err(|_| ExchangeError::MpcUnavailable)?;
        let signature =
            hex::decode(&signed.signature_hex).map_err(|_| ExchangeError::MpcUnavailable)?;
        let body = match signed.body_hex {
            Some(text) => hex::decode(text).map_err(|_| ExchangeError::MpcUnavailable)?,
            None => request.body.clone(),
        };
        if !ceremony::verify(
            &self.public_key,
            &request.venue_id,
            &request.token,
            &body,
            &signature,
        ) {
            log::warn!("mpc signature failed verification");
            return Err(ExchangeError::MpcUnavailable);
        }
        Ok((body, signature))
    }
}

impl HotSigner for MpcSigner {
    async fn sign(&self, request: &SigningRequest) -> Result<Vec<u8>> {
        let (body, signature) = self.request(request).await?;
        if body != request.body {
            return Err(ExchangeError::MpcUnavailable);
        }
        Ok(signature)
    }

    async fn sign_chain(&self, request: &SigningRequest) -> Result<(Vec<u8>, Vec<u8>)> {
        self.request(request).await
    }
}

pub fn participant_app(node: Arc<Mutex<ParticipantNode>>, token: String) -> Router {
    Router::new()
        .route("/health", get(participant_health))
        .route("/v1/commit", post(commit))
        .route("/v1/partial", post(partial))
        .route("/v1/round", post(round))
        .with_state(ParticipantState { node, token })
}

pub fn coordinator_app(coordinator: Arc<Mutex<Coordinator>>) -> Router {
    Router::new()
        .route("/health", get(coordinator_health))
        .route("/v1/sign", post(sign))
        .with_state(coordinator)
}

pub async fn serve(addr: &str, app: Router) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    log::info!("mpc listening on {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[derive(Clone)]
struct ParticipantState {
    node: Arc<Mutex<ParticipantNode>>,
    token: String,
}

async fn participant_health(State(state): State<ParticipantState>) -> Json<serde_json::Value> {
    let node = state.node.lock().await;
    Json(serde_json::json!({
        "role": "participant",
        "site": node.site(),
        "region": "vn",
        "up": node.up,
    }))
}

async fn commit(
    State(state): State<ParticipantState>,
    headers: HeaderMap,
    Json(body): Json<CommitReq>,
) -> std::result::Result<Json<CommitRes>, StatusCode> {
    if !authorized(&headers, &state.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let bytes = hex::decode(&body.body_hex).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut node = state.node.lock().await;
    let point = node
        .commit(body.request_id, &body.set, &bytes)
        .ok_or(StatusCode::CONFLICT)?;
    Ok(Json(CommitRes {
        r_hex: hex::encode(point),
    }))
}

async fn partial(
    State(state): State<ParticipantState>,
    headers: HeaderMap,
    Json(body): Json<PartialReq>,
) -> std::result::Result<Json<PartialRes>, StatusCode> {
    if !authorized(&headers, &state.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let combined = hex::decode(&body.r_hex).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut node = state.node.lock().await;
    let part = node
        .partial(body.request_id, &body.set, &combined)
        .ok_or(StatusCode::CONFLICT)?;
    Ok(Json(PartialRes {
        z_hex: hex::encode(part),
    }))
}

/// One message of a real-chain ceremony. The opening message carries the envelope.
async fn round(
    State(state): State<ParticipantState>,
    headers: HeaderMap,
    Json(body): Json<RoundReq>,
) -> std::result::Result<Json<RoundRes>, StatusCode> {
    if !authorized(&headers, &state.token) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let bytes = hex::decode(&body.data_hex).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut node = state.node.lock_owned().await;
    let out = tokio::task::spawn_blocking(move || match body.open {
        Some(open) => node.ceremony_start(body.id, &open.set, &open.venue_id, &open.token, &bytes),
        None => node.ceremony_next(body.id, &bytes),
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::CONFLICT)?;
    Ok(Json(RoundRes {
        data_hex: hex::encode(out),
    }))
}

#[derive(Serialize, Deserialize)]
struct RoundOpen {
    set: Vec<u8>,
    venue_id: String,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct RoundReq {
    id: Uuid,
    open: Option<RoundOpen>,
    data_hex: String,
}

#[derive(Serialize, Deserialize)]
struct RoundRes {
    data_hex: String,
}

async fn relay(
    http: &reqwest::Client,
    peer: &Peer,
    peer_token: &str,
    message: RoundReq,
) -> std::result::Result<Vec<u8>, CeremonyFail> {
    let response = http
        .post(format!("{}/v1/round", peer.url.trim_end_matches('/')))
        .timeout(Duration::from_secs(30))
        .bearer_auth(peer_token)
        .json(&message)
        .send()
        .await
        .map_err(|_| CeremonyFail::Down(peer.index))?;
    if !response.status().is_success() {
        return Err(CeremonyFail::Down(peer.index));
    }
    let body: RoundRes = response.json().await.map_err(|_| CeremonyFail::Bad)?;
    hex::decode(body.data_hex).map_err(|_| CeremonyFail::Bad)
}

async fn chain_set(
    http: &reqwest::Client,
    peers: &[Peer],
    peer_token: &str,
    public: &[u8],
    request: &SigningRequest,
    set: &[u8],
) -> std::result::Result<(Vec<u8>, Vec<String>), CeremonyFail> {
    let jobs = ceremony::jobs(public, &request.venue_id, &request.token, &request.body)
        .ok_or(CeremonyFail::Bad)?;
    let find = |i: usize| {
        peers
            .iter()
            .find(|peer| Some(&peer.index) == set.get(i))
            .ok_or(CeremonyFail::Bad)
    };
    let (left, right) = (find(0)?, find(1)?);
    let id = Uuid::new_v4();
    let open = || RoundReq {
        id,
        open: Some(RoundOpen {
            set: set.to_vec(),
            venue_id: request.venue_id.clone(),
            token: request.token.clone(),
        }),
        data_hex: hex::encode(&request.body),
    };
    let (mut a, mut b) = tokio::try_join!(
        relay(http, left, peer_token, open()),
        relay(http, right, peer_token, open())
    )?;
    let next = |data: &[u8]| RoundReq {
        id,
        open: None,
        data_hex: hex::encode(data),
    };
    for _ in 0..ceremony::rounds(&jobs) {
        (a, b) = tokio::try_join!(
            relay(http, left, peer_token, next(&b)),
            relay(http, right, peer_token, next(&a))
        )?;
    }
    let signature = ceremony::finish(&jobs, &a, &b).ok_or(CeremonyFail::Bad)?;
    let sites = set
        .iter()
        .map(|index| threshold::site_of(*index).unwrap_or("invalid").to_string())
        .collect();
    Ok((signature, sites))
}

async fn coordinator_health(
    State(coordinator): State<Arc<Mutex<Coordinator>>>,
) -> Json<serde_json::Value> {
    let coordinator = coordinator.lock().await;
    Json(serde_json::json!({
        "role": "coordinator",
        "region": "vn",
        "n": threshold::PARTICIPANTS,
        "t": threshold::THRESHOLD,
        "peers": coordinator.peers.len(),
        "paused": coordinator.runtime.is_paused(),
    }))
}

async fn sign(
    State(coordinator): State<Arc<Mutex<Coordinator>>>,
    headers: HeaderMap,
    Json(wire): Json<WireSign>,
) -> std::result::Result<Json<SignOk>, (StatusCode, Json<serde_json::Value>)> {
    let mut coordinator = coordinator.lock().await;
    if !authorized(&headers, &coordinator.client_token) {
        return Err(refuse(StatusCode::UNAUTHORIZED, "auth"));
    }
    let mut request = wire
        .to_request()
        .map_err(|_| refuse(StatusCode::BAD_REQUEST, "body"))?;
    let public = coordinator.public_key.clone();
    coordinator.runtime.set_public(&public);
    let earlier = coordinator.runtime.signed_before(&request);
    if let Some(body) = &earlier {
        request.body = body.clone();
    }
    if earlier.is_none() {
        let live = if let Some(book) = coordinator.book.as_ref() {
            match book.ceiling(&request.venue_id, &request.token).await {
                Ok(ceiling) => match book.destination_ok(&request).await {
                    Ok(()) => Ok(Some(ceiling)),
                    Err(hold) => Err(hold),
                },
                Err(hold) => Err(hold),
            }
        } else {
            Ok(None)
        };
        match live {
            Ok(Some(ceiling)) => coordinator.runtime.set_ceiling(ceiling),
            Ok(None) => {}
            Err(hold) => {
                coordinator.runtime.hold(&request, hold, &[]);
                coordinator.audit_or_refuse()?;
                return Err(refuse(StatusCode::CONFLICT, hold.reason()));
            }
        }
    }
    match coordinator.runtime.gate(&request) {
        Ok(cluster::Gate::Replay {
            signature,
            participants,
        }) => {
            coordinator.audit_or_refuse()?;
            return Ok(Json(SignOk {
                signature_hex: hex::encode(signature),
                participants,
                body_hex: earlier.map(hex::encode),
            }));
        }
        Ok(cluster::Gate::Fresh) => {}
        Err(hold) => {
            coordinator.audit_or_refuse()?;
            return Err(refuse(StatusCode::CONFLICT, hold.reason()));
        }
    }
    let peers = coordinator.peers.clone();
    let peer_token = coordinator.peer_token.clone();
    let http = coordinator.http.clone();
    let signed = ceremony(&http, &peers, &peer_token, &public, &request).await;
    match signed {
        Ok((signature, participants)) => {
            if !ceremony::verify(
                &public,
                &request.venue_id,
                &request.token,
                &request.body,
                &signature,
            ) {
                coordinator.runtime.hold(&request, Hold::Quorum, &[]);
                coordinator.audit_or_refuse()?;
                return Err(refuse(StatusCode::CONFLICT, "quorum"));
            }
            if let Err(error) = coordinator.persist_state(&request, &signature, &participants) {
                log::warn!("mpc state write failed: {error}");
                coordinator
                    .runtime
                    .hold(&request, Hold::Quorum, &participants);
                coordinator.audit_or_refuse()?;
                return Err(refuse(StatusCode::CONFLICT, "quorum"));
            }
            coordinator
                .runtime
                .commit_signature(&request, signature.clone(), &participants);
            coordinator.audit_or_refuse()?;
            Ok(Json(SignOk {
                signature_hex: hex::encode(signature),
                participants,
                body_hex: None,
            }))
        }
        Err(hold) => {
            coordinator.runtime.hold(&request, hold, &[]);
            coordinator.audit_or_refuse()?;
            Err(refuse(StatusCode::CONFLICT, hold.reason()))
        }
    }
}

impl Coordinator {
    fn persist_audit(&self) -> bool {
        let Some(line) = self.runtime.last_audit() else {
            return true;
        };
        if let Some(path) = &self.audit_path {
            if let Err(error) = append_private(path, line) {
                log::warn!("mpc audit write failed: {error}");
                crate::assurance::pause_signing_if_configured("audit");
                return false;
            }
        }
        if let Err(error) = crate::assurance::accept_mpc_line(line) {
            log::warn!("security audit rejected an mpc line: {error}");
            crate::assurance::pause_signing_if_configured("audit");
            return false;
        }
        true
    }

    fn audit_or_refuse(&self) -> std::result::Result<(), (StatusCode, Json<serde_json::Value>)> {
        if self.persist_audit() {
            Ok(())
        } else {
            Err(refuse(StatusCode::CONFLICT, "audit"))
        }
    }

    fn persist_state(
        &self,
        request: &SigningRequest,
        signature: &[u8],
        participants: &[String],
    ) -> std::io::Result<()> {
        let Some(path) = &self.state_path else {
            return Ok(());
        };
        append_private(path, &cluster::state_line(request, signature, participants))
    }
}

fn append_private(path: &std::path::Path, line: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{line}")?;
    Ok(())
}

enum CeremonyFail {
    Down(u8),
    Bad,
}

async fn ceremony(
    http: &reqwest::Client,
    peers: &[Peer],
    peer_token: &str,
    public: &[u8],
    request: &SigningRequest,
) -> std::result::Result<(Vec<u8>, Vec<String>), Hold> {
    let indexes: Vec<u8> = peers.iter().map(|peer| peer.index).collect();
    let mut failed = HashSet::new();
    for set in combinations(&indexes, threshold::THRESHOLD) {
        if set.iter().any(|index| failed.contains(index)) {
            continue;
        }
        match one_set(http, peers, peer_token, public, request, &set).await {
            Ok(done) => return Ok(done),
            Err(CeremonyFail::Down(index)) => {
                failed.insert(index);
            }
            Err(CeremonyFail::Bad) => {}
        }
    }
    Err(Hold::Quorum)
}

async fn one_set(
    http: &reqwest::Client,
    peers: &[Peer],
    peer_token: &str,
    public: &[u8],
    request: &SigningRequest,
    set: &[u8],
) -> std::result::Result<(Vec<u8>, Vec<String>), CeremonyFail> {
    if Envelope::is_envelope(&request.body) {
        return chain_set(http, peers, peer_token, public, request, set).await;
    }
    let body_hex = hex::encode(&request.body);
    let mut commitments = Vec::new();
    for index in set {
        let peer = peers
            .iter()
            .find(|peer| peer.index == *index)
            .ok_or(CeremonyFail::Bad)?;
        let response = http
            .post(format!("{}/v1/commit", peer.url.trim_end_matches('/')))
            .bearer_auth(peer_token)
            .json(&CommitReq {
                request_id: request.request_id,
                set: set.to_vec(),
                body_hex: body_hex.clone(),
            })
            .send()
            .await
            .map_err(|_| CeremonyFail::Down(*index))?;
        if !response.status().is_success() {
            return Err(CeremonyFail::Down(*index));
        }
        let body: CommitRes = response.json().await.map_err(|_| CeremonyFail::Bad)?;
        let point = hex::decode(&body.r_hex).map_err(|_| CeremonyFail::Bad)?;
        commitments.push((*index, point));
    }
    let combined = threshold::combined_commitment(&commitments).ok_or(CeremonyFail::Bad)?;
    let r_hex = hex::encode(&combined);
    let mut partials = Vec::new();
    let mut sites = Vec::new();
    for index in set {
        let peer = peers
            .iter()
            .find(|peer| peer.index == *index)
            .ok_or(CeremonyFail::Bad)?;
        let response = http
            .post(format!("{}/v1/partial", peer.url.trim_end_matches('/')))
            .bearer_auth(peer_token)
            .json(&PartialReq {
                request_id: request.request_id,
                set: set.to_vec(),
                r_hex: r_hex.clone(),
            })
            .send()
            .await
            .map_err(|_| CeremonyFail::Down(*index))?;
        if !response.status().is_success() {
            return Err(CeremonyFail::Down(*index));
        }
        let body: PartialRes = response.json().await.map_err(|_| CeremonyFail::Bad)?;
        let part = hex::decode(&body.z_hex).map_err(|_| CeremonyFail::Bad)?;
        partials.push((*index, part));
        sites.push(threshold::site_of(*index).unwrap_or("invalid").to_string());
    }
    let signature = threshold::combine(public, &request.body, set, &commitments, &partials)
        .ok_or(CeremonyFail::Bad)?;
    Ok((signature, sites))
}

fn combinations(items: &[u8], size: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut current = Vec::new();
    fn walk(
        items: &[u8],
        size: usize,
        start: usize,
        current: &mut Vec<u8>,
        out: &mut Vec<Vec<u8>>,
    ) {
        if current.len() == size {
            out.push(current.clone());
            return;
        }
        for index in start..items.len() {
            current.push(items[index]);
            walk(items, size, index + 1, current, out);
            current.pop();
        }
    }
    walk(items, size, 0, &mut current, &mut out);
    out
}

fn authorized(headers: &HeaderMap, expected: &str) -> bool {
    let Some(value) = headers.get(axum::http::header::AUTHORIZATION) else {
        return false;
    };
    let Ok(text) = value.to_str() else {
        return false;
    };
    let Some(token) = text.strip_prefix("Bearer ") else {
        return false;
    };
    tokens_eq(token.as_bytes(), expected.as_bytes())
}

fn tokens_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right) {
        diff |= a ^ b;
    }
    diff == 0
}

fn refuse(status: StatusCode, code: &str) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(serde_json::json!({ "code": code })))
}

#[derive(Serialize, Deserialize)]
struct WireSign {
    request_id: Uuid,
    subject_id: Uuid,
    attempt_id: Uuid,
    venue_id: String,
    token: String,
    tier: String,
    from: String,
    destination: String,
    amount: String,
    gas: String,
    nonce: i64,
    kind: String,
    body_hex: String,
}

impl WireSign {
    fn from_request(request: &SigningRequest) -> Self {
        Self {
            request_id: request.request_id,
            subject_id: request.subject_id,
            attempt_id: request.attempt_id,
            venue_id: request.venue_id.clone(),
            token: request.token.clone(),
            tier: request.tier.clone(),
            from: request.from.clone(),
            destination: request.destination.clone(),
            amount: request.amount.to_string(),
            gas: request.gas.to_string(),
            nonce: request.nonce,
            kind: match request.kind {
                SignKind::Withdrawal => "withdrawal".to_string(),
                SignKind::WalletTransfer => "wallet_transfer".to_string(),
            },
            body_hex: hex::encode(&request.body),
        }
    }

    fn to_request(&self) -> std::result::Result<SigningRequest, ()> {
        let kind = match self.kind.as_str() {
            "withdrawal" => SignKind::Withdrawal,
            "wallet_transfer" => SignKind::WalletTransfer,
            _ => return Err(()),
        };
        let body = hex::decode(&self.body_hex).map_err(|_| ())?;
        Ok(SigningRequest {
            request_id: self.request_id,
            subject_id: self.subject_id,
            attempt_id: self.attempt_id,
            venue_id: self.venue_id.clone(),
            token: self.token.clone(),
            tier: self.tier.clone(),
            from: self.from.clone(),
            destination: self.destination.clone(),
            amount: parse_u128(&self.amount)?,
            gas: parse_u128(&self.gas)?,
            nonce: self.nonce,
            kind,
            body,
        })
    }
}

fn parse_u128(text: &str) -> std::result::Result<u128, ()> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(());
    }
    text.parse().map_err(|_| ())
}

#[derive(Serialize, Deserialize)]
struct CommitReq {
    request_id: Uuid,
    set: Vec<u8>,
    body_hex: String,
}

#[derive(Serialize, Deserialize)]
struct CommitRes {
    r_hex: String,
}

#[derive(Serialize, Deserialize)]
struct PartialReq {
    request_id: Uuid,
    set: Vec<u8>,
    r_hex: String,
}

#[derive(Serialize, Deserialize)]
struct PartialRes {
    z_hex: String,
}

#[derive(Serialize, Deserialize)]
struct SignOk {
    signature_hex: String,
    participants: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body_hex: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custody::chain;
    use crate::custody::mpc::cluster::test_policy;
    use crate::custody::mpc::threshold::{self, ParticipantNode};

    fn withdrawal(dest: &str, amount: u128) -> SigningRequest {
        let attempt = Uuid::new_v4();
        let body = chain::withdrawal_body(attempt, "from-hot", dest, amount, 1, 0);
        SigningRequest {
            request_id: Uuid::new_v4(),
            subject_id: Uuid::new_v4(),
            attempt_id: attempt,
            venue_id: "vn".into(),
            token: "BASE".into(),
            tier: "hot".into(),
            from: "from-hot".into(),
            destination: dest.into(),
            amount,
            gas: 1,
            nonce: 0,
            kind: SignKind::Withdrawal,
            body,
        }
    }

    #[tokio::test]
    async fn http_quorum_holds_when_two_participants_are_down() {
        let dealt = threshold::deal();
        let peer_token = "p".repeat(32);
        let client_token = "c".repeat(32);
        let mut nodes = Vec::new();
        let mut peers = Vec::new();
        let mut tasks = Vec::new();
        for share in &dealt.shares {
            let node = ParticipantNode::open(share, &dealt.public).expect("share");
            let node = Arc::new(Mutex::new(node));
            nodes.push(Arc::clone(&node));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            peers.push(Peer {
                index: share.index,
                url: format!("http://{addr}"),
            });
            let app = participant_app(node, peer_token.clone());
            tasks.push(tokio::spawn(async move {
                axum::serve(listener, app).await.ok();
            }));
        }
        let dir = std::env::temp_dir().join(format!("mpc-http-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let audit_path = dir.join("audit");
        let mut runtime = Runtime::new(test_policy("BASE", 1_000, 5_000, 20));
        runtime.allow("dest-a");
        let coordinator = Coordinator {
            runtime,
            public_key: dealt.public.clone(),
            peers,
            client_token: client_token.clone(),
            peer_token,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(2))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
            state_path: None,
            audit_path: Some(audit_path.clone()),
            book: None,
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = coordinator_app(Arc::new(Mutex::new(coordinator)));
        tasks.push(tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        }));
        let health = reqwest::Client::new();
        let health_url = format!("http://{addr}/health");
        let mut ready = false;
        for _ in 0..50 {
            if health.get(&health_url).send().await.is_ok() {
                ready = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(ready, "coordinator did not start");

        let signer = MpcSigner::connect(
            &format!("http://{addr}"),
            &client_token,
            dealt.public.clone(),
        )
        .unwrap();
        let request = withdrawal("dest-a", 40);
        let signature = signer.sign(&request).await.expect("sign");
        assert!(threshold::verify(&dealt.public, &request.body, &signature));
        nodes[0].lock().await.up = false;
        assert!(signer.sign(&withdrawal("dest-a", 30)).await.is_ok());
        nodes[1].lock().await.up = false;
        let held = signer.sign(&withdrawal("dest-a", 20)).await;
        assert!(matches!(held, Err(ExchangeError::MpcUnavailable)));

        let audit = std::fs::read_to_string(&audit_path).unwrap();
        assert!(audit.contains("quorum"));
        assert!(!audit.contains(&hex::encode(&signature)));
        for share in &dealt.shares {
            assert!(
                !audit.contains(&hex::encode(share.bytes)),
                "audit leaked a share"
            );
        }
        for task in tasks {
            task.abort();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn http_relays_real_chain_ceremonies() {
        use crate::custody::adapter::Declaration;
        let declaration = Declaration::parse("evm", "eip155:31337", None).unwrap();
        let dealt = threshold::deal();
        let (peer_token, client_token) = ("p".repeat(32), "c".repeat(32));
        let mut peers = Vec::new();
        for share in &dealt.shares {
            let mut node = ParticipantNode::open(share, &dealt.public).unwrap();
            node.up = share.index != 1;
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            peers.push(Peer {
                index: share.index,
                url: format!("http://{}", listener.local_addr().unwrap()),
            });
            let app = participant_app(Arc::new(Mutex::new(node)), peer_token.clone());
            tokio::spawn(async move { axum::serve(listener, app).await.ok() });
        }
        let envelope =
            ceremony::tests::sample(&dealt.public, &declaration, "tier/hot", Uuid::new_v4());
        let mut policy = test_policy("BASE", 100_000, 500_000, envelope.fee);
        policy.assets[0].chain = declaration;
        let mut runtime = Runtime::new(policy);
        runtime.allow(&envelope.to);
        let coordinator = Coordinator {
            runtime,
            public_key: dealt.public.clone(),
            peers,
            client_token: client_token.clone(),
            peer_token,
            http: reqwest::Client::new(),
            state_path: None,
            audit_path: None,
            book: None,
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = coordinator_app(Arc::new(Mutex::new(coordinator)));
        tokio::spawn(async move { axum::serve(listener, app).await.ok() });
        let signer =
            MpcSigner::connect(&format!("http://{addr}"), &client_token, dealt.public).unwrap();
        let signature = signer
            .sign(&cluster::tests::chain_request(&envelope))
            .await
            .expect("sign");
        assert_eq!(signature.len(), 65);
    }

    #[test]
    fn a_failed_audit_file_is_not_treated_as_saved() {
        let dir = std::env::temp_dir().join(format!("mpc-audit-dir-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut runtime = Runtime::new(test_policy("BASE", 1_000, 5_000, 20));
        let request = withdrawal("dest-a", 1);
        assert!(runtime.gate(&request).is_err());
        let coordinator = Coordinator {
            runtime,
            public_key: Vec::new(),
            peers: Vec::new(),
            client_token: "c".repeat(32),
            peer_token: "p".repeat(32),
            http: reqwest::Client::new(),
            state_path: None,
            audit_path: Some(dir.clone()),
            book: None,
        };
        assert!(!coordinator.persist_audit());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
