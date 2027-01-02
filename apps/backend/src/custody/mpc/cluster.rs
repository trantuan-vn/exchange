//! Policy gate in front of a ceremony. The coordinator applies this itself.
//! It does not trust a claim that the wallet already approved the request.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use chrono::Utc;
use uuid::Uuid;

#[cfg(any(test, feature = "mpc-test"))]
use super::threshold::{self, ParticipantNode};
use crate::custody::adapter::envelope::Envelope;
use crate::custody::adapter::keys::{self, KeyPath};
use crate::custody::adapter::{Declaration, Family};
use crate::custody::chain;
use crate::custody::signer::{SignKind, SigningRequest};
#[cfg(any(test, feature = "mpc-test"))]
use crate::errors::{ExchangeError, Result};

#[derive(Clone)]
pub struct AssetCeiling {
    pub token: String,
    pub hot_per_tx: u128,
    pub hot_daily: u128,
    pub warm_per_tx: u128,
    pub warm_daily: u128,
    pub max_gas: u128,
    /// The chain this token lives on, as the coordinator knows it.
    pub chain: Declaration,
}

#[derive(Clone)]
pub struct ClusterPolicy {
    pub region: String,
    pub paused: bool,
    pub venue_id: String,
    pub assets: Vec<AssetCeiling>,
    pub whitelist: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Quorum,
    Paused,
    Whitelist,
    Limit,
    Body,
    Conflict,
    Venue,
    Tier,
    Gas,
    Book,
}

impl Hold {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Quorum => "quorum",
            Self::Paused => "paused",
            Self::Whitelist => "whitelist",
            Self::Limit => "limit",
            Self::Body => "body",
            Self::Conflict => "conflict",
            Self::Venue => "venue",
            Self::Tier => "tier",
            Self::Gas => "gas",
            Self::Book => "book",
        }
    }
}

struct SignedRecord {
    nonce: i64,
    body_hash: String,
    signature: Vec<u8>,
    participants: Vec<String>,
    token: String,
    tier: String,
    amount: u128,
    day: String,
    /// Real-chain body, kept so a retry with other funding gets the signed one back.
    body: Option<Vec<u8>>,
}

pub struct Runtime {
    policy: ClusterPolicy,
    records: HashMap<(u8, Uuid), Vec<SignedRecord>>,
    audit: Vec<String>,
    pause_path: Option<std::path::PathBuf>,
    public: Vec<u8>,
    book_backed: bool,
}

pub enum Gate {
    Replay {
        signature: Vec<u8>,
        participants: Vec<String>,
    },
    Fresh,
}

impl Runtime {
    pub fn new(policy: ClusterPolicy) -> Self {
        Self {
            policy,
            records: HashMap::new(),
            audit: Vec::new(),
            pause_path: None,
            public: Vec::new(),
            book_backed: false,
        }
    }

    pub fn use_book(&mut self) {
        self.book_backed = true;
    }

    pub fn set_ceiling(&mut self, ceiling: AssetCeiling) {
        if let Some(existing) = self
            .policy
            .assets
            .iter_mut()
            .find(|asset| asset.token == ceiling.token)
        {
            *existing = ceiling;
        } else {
            self.policy.assets.push(ceiling);
        }
    }

    /// Cluster point, needed to check addresses of real-chain bodies.
    pub fn set_public(&mut self, public: &[u8]) {
        self.public = public.to_vec();
    }

    /// Rebuild a real-chain body from the approved fields and the coordinator's declaration.
    fn chain_body_ok(
        &self,
        declaration: &Declaration,
        request: &SigningRequest,
    ) -> std::result::Result<(), Hold> {
        let given = Envelope::decode(&request.body).ok_or(Hold::Body)?;
        let id = match request.kind {
            SignKind::Withdrawal => request.attempt_id,
            SignKind::WalletTransfer => request.subject_id,
        };
        let expected = Envelope {
            network: declaration.family.as_str().to_string(),
            network_id: declaration.network_id.clone(),
            contract: declaration.contract.clone(),
            id,
            from: request.from.clone(),
            from_path: given.from_path.clone(),
            to: request.destination.clone(),
            to_path: given.to_path.clone(),
            amount: request.amount,
            fee: request.gas,
            funding: given.funding.clone(),
        };
        if expected.encode() != request.body {
            return Err(Hold::Body);
        }
        for path in expected.source_paths().ok_or(Hold::Body)? {
            let allowed = path.pool() == "hot" || (request.tier == "warm" && path.pool() == "warm");
            if !allowed {
                return Err(Hold::Tier);
            }
        }
        let master = keys::decode_point(&self.public).ok_or(Hold::Body)?;
        let adapter = declaration.adapter().map_err(|_| Hold::Body)?;
        let to = adapter
            .validate_address(declaration, &expected.to)
            .ok_or(Hold::Body)?;
        match (request.kind, &expected.to_path) {
            (SignKind::WalletTransfer, Some(_)) if to != expected.from => {}
            (SignKind::Withdrawal, None) => {
                let ours = keys::TIERS.iter().any(|tier| {
                    declaration
                        .derive(
                            &master,
                            &request.venue_id,
                            &request.token,
                            &KeyPath::Tier(tier),
                        )
                        .as_deref()
                        == Some(to.as_str())
                });
                if ours || to == expected.from {
                    return Err(Hold::Body);
                }
            }
            _ => return Err(Hold::Body),
        }
        super::ceremony::jobs(
            &self.public,
            &request.venue_id,
            &request.token,
            &request.body,
        )
        .ok_or(Hold::Body)?;
        Ok(())
    }

    pub fn set_pause_path(&mut self, path: impl AsRef<Path>) {
        self.pause_path = Some(path.as_ref().to_path_buf());
    }

    pub fn allow(&mut self, destination: &str) {
        self.policy.whitelist.insert(destination.to_string());
    }

    pub fn audit_text(&self) -> String {
        self.audit.join("\n")
    }

    pub fn last_audit(&self) -> Option<&str> {
        self.audit.last().map(String::as_str)
    }

    pub fn is_paused(&self) -> bool {
        self.paused()
    }

    /// The body already signed for this attempt when the signer, having lost it, rebuilt the
    /// same payment with other funding. Two bodies for one payment are never signed.
    pub fn signed_before(&self, request: &SigningRequest) -> Option<Vec<u8>> {
        let wanted = Envelope::decode(&request.body)?;
        let record = self
            .records
            .get(&record_key(request))?
            .iter()
            .find(|row| row.nonce == request.nonce && row.token == request.token)?;
        let body = record.body.as_ref()?;
        let signed = Envelope::decode(body)?;
        let same = signed.id == wanted.id
            && signed.network == wanted.network
            && signed.network_id == wanted.network_id
            && signed.contract == wanted.contract
            && signed.to == wanted.to
            && signed.amount == wanted.amount
            && signed.to_path == wanted.to_path
            && (request.kind == SignKind::Withdrawal || signed.from == wanted.from);
        (same && *body != request.body).then(|| body.clone())
    }

    pub fn gate(&mut self, request: &SigningRequest) -> std::result::Result<Gate, Hold> {
        // A stored body is returned before pause and the daily cap. A retry must not
        // start a ceremony, and it must not be refused because the first signature
        // already counted toward the ceiling.
        let hash = body_hash(&request.body);
        let key = record_key(request);
        if let Some(existing) = self.records.get(&key) {
            if let Some(same) = existing.iter().find(|row| row.body_hash == hash) {
                let signature = same.signature.clone();
                let participants = same.participants.clone();
                self.line(request, "allow", "idempotent", "signed", &participants);
                return Ok(Gate::Replay {
                    signature,
                    participants,
                });
            }
            if existing
                .iter()
                .any(|row| row.nonce == request.nonce || row.nonce > request.nonce)
            {
                self.hold(request, Hold::Conflict, &[]);
                return Err(Hold::Conflict);
            }
        }
        if self.paused() {
            self.hold(request, Hold::Paused, &[]);
            return Err(Hold::Paused);
        }
        if let Err(hold) = self.policy_ok(request) {
            self.hold(request, hold, &[]);
            return Err(hold);
        }
        Ok(Gate::Fresh)
    }

    pub fn commit_signature(
        &mut self,
        request: &SigningRequest,
        signature: Vec<u8>,
        participants: &[String],
    ) {
        let day = today();
        let record = SignedRecord {
            nonce: request.nonce,
            body_hash: body_hash(&request.body),
            signature,
            participants: participants.to_vec(),
            token: request.token.clone(),
            tier: request.tier.clone(),
            amount: request.amount,
            day,
            body: Envelope::is_envelope(&request.body).then(|| request.body.clone()),
        };
        self.records
            .entry(record_key(request))
            .or_default()
            .push(record);
        self.line(request, "allow", "ok", "signed", participants);
    }

    pub fn hold(&mut self, request: &SigningRequest, hold: Hold, participants: &[String]) {
        self.line(request, "deny", hold.reason(), "held", participants);
    }

    fn paused(&self) -> bool {
        self.policy.paused || self.pause_path.as_ref().is_some_and(|path| path.exists())
    }

    fn policy_ok(&self, request: &SigningRequest) -> std::result::Result<(), Hold> {
        if request.venue_id != self.policy.venue_id || request.venue_id != "vn" {
            return Err(Hold::Venue);
        }
        let declared = self
            .policy
            .assets
            .iter()
            .find(|asset| asset.token == request.token)
            .map(|asset| &asset.chain)
            .filter(|chain| chain.family != Family::Sim);
        if request.kind == SignKind::WalletTransfer
            && (request.tier != "hot"
                || (declared.is_none() && request.gas != 0)
                || request.nonce != 0)
        {
            return Err(Hold::Tier);
        }
        if request.tier != "hot" && request.tier != "warm" {
            return Err(Hold::Tier);
        }
        let max_body = if declared.is_some() {
            super::ceremony::MAX_BODY
        } else {
            4096
        };
        if request.body.is_empty()
            || request.body.len() > max_body
            || request.destination.is_empty()
            || request.destination.len() > 256
            || request.from.is_empty()
            || request.from.len() > 256
            || request.token.is_empty()
            || request.token.len() > 32
            || request.amount == 0
        {
            return Err(Hold::Body);
        }
        if let Some(declaration) = declared {
            self.chain_body_ok(declaration, request)?;
        } else {
            let expected = match request.kind {
                SignKind::Withdrawal => chain::withdrawal_body(
                    request.attempt_id,
                    &request.from,
                    &request.destination,
                    request.amount,
                    request.gas,
                    request.nonce,
                ),
                SignKind::WalletTransfer => chain::wallet_transfer_body(
                    request.subject_id,
                    &request.from,
                    &request.destination,
                    request.amount,
                ),
            };
            if expected != request.body {
                return Err(Hold::Body);
            }
        }
        if !self.book_backed {
            let listed = self.policy.whitelist.contains(&request.destination)
                || declared.is_some_and(|declaration| {
                    declaration.ignores_case(&request.destination)
                        && self
                            .policy
                            .whitelist
                            .iter()
                            .any(|entry| entry.eq_ignore_ascii_case(&request.destination))
                });
            if !listed {
                return Err(Hold::Whitelist);
            }
        }
        let ceiling = self
            .policy
            .assets
            .iter()
            .find(|asset| asset.token == request.token)
            .ok_or(Hold::Limit)?;
        if request.gas > ceiling.max_gas {
            return Err(Hold::Gas);
        }
        let (per_tx, daily) = match request.tier.as_str() {
            "hot" => (ceiling.hot_per_tx, ceiling.hot_daily),
            "warm" => (ceiling.warm_per_tx, ceiling.warm_daily),
            _ => return Err(Hold::Tier),
        };
        if request.amount > per_tx {
            return Err(Hold::Limit);
        }
        let used = self.spent_today(&request.token, &request.tier);
        if used.saturating_add(request.amount) > daily {
            return Err(Hold::Limit);
        }
        Ok(())
    }

    fn spent_today(&self, token: &str, tier: &str) -> u128 {
        let day = today();
        self.records
            .values()
            .flat_map(|rows| rows.iter())
            .filter(|row| row.token == token && row.tier == tier && row.day == day)
            .fold(0u128, |sum, row| sum.saturating_add(row.amount))
    }

    fn line(
        &mut self,
        request: &SigningRequest,
        policy: &str,
        reason: &str,
        outcome: &str,
        participants: &[String],
    ) {
        let sites = participants.join(",");
        self.audit.push(format!(
            r#"{{"request_id":"{}","subject_id":"{}","policy":"{policy}","reason":"{reason}","participants":"{sites}","outcome":"{outcome}"}}"#,
            request.request_id, request.subject_id
        ));
    }
}

fn record_key(request: &SigningRequest) -> (u8, Uuid) {
    let kind = match request.kind {
        SignKind::Withdrawal => 1,
        SignKind::WalletTransfer => 2,
    };
    (kind, request.subject_id)
}

fn body_hash(body: &[u8]) -> String {
    crate::custody::sha256_hex(body)
}

fn today() -> String {
    Utc::now().format("%Y-%m-%d").to_string()
}

#[cfg(any(test, feature = "mpc-test"))]
struct LocalInner {
    nodes: Vec<ParticipantNode>,
    runtime: Runtime,
    public: Vec<u8>,
    fingerprints: Vec<String>,
}

#[cfg(any(test, feature = "mpc-test"))]
pub struct LocalCluster {
    inner: std::sync::Mutex<LocalInner>,
}

#[cfg(any(test, feature = "mpc-test"))]
impl LocalCluster {
    pub fn deal(policy: ClusterPolicy) -> Self {
        let dealt = threshold::deal();
        let fingerprints = dealt
            .shares
            .iter()
            .map(|share| hex::encode(share.bytes))
            .collect();
        let nodes = dealt
            .shares
            .iter()
            .map(|share| ParticipantNode::open(share, &dealt.public).expect("share opens"))
            .collect();
        let mut runtime = Runtime::new(policy);
        runtime.set_public(&dealt.public);
        Self {
            inner: std::sync::Mutex::new(LocalInner {
                nodes,
                runtime,
                public: dealt.public,
                fingerprints,
            }),
        }
    }

    pub fn public_key(&self) -> Vec<u8> {
        self.inner.lock().expect("cluster").public.clone()
    }

    pub fn allow(&self, destination: &str) {
        self.inner
            .lock()
            .expect("cluster")
            .runtime
            .allow(destination);
    }

    pub fn set_pause_path(&self, path: impl AsRef<Path>) {
        self.inner
            .lock()
            .expect("cluster")
            .runtime
            .set_pause_path(path);
    }

    pub fn stop(&self, index: u8) {
        let mut inner = self.inner.lock().expect("cluster");
        if let Some(node) = inner.nodes.iter_mut().find(|node| node.index() == index) {
            node.up = false;
        }
    }

    pub fn audit_text(&self) -> String {
        self.inner.lock().expect("cluster").runtime.audit_text()
    }

    /// Share hex for tests that assert the audit line does not contain it. Do not log this.
    pub fn share_hexes(&self) -> Vec<String> {
        self.inner.lock().expect("cluster").fingerprints.clone()
    }

    pub fn sign_local(&self, request: &SigningRequest) -> std::result::Result<Vec<u8>, Hold> {
        self.inner.lock().expect("cluster").sign_local(request)
    }
}

#[cfg(any(test, feature = "mpc-test"))]
impl crate::custody::signer::HotSigner for LocalCluster {
    async fn sign(&self, request: &SigningRequest) -> Result<Vec<u8>> {
        self.sign_local(request).map_err(hold_error)
    }

    async fn sign_chain(&self, request: &SigningRequest) -> Result<(Vec<u8>, Vec<u8>)> {
        let mut inner = self.inner.lock().expect("cluster");
        let mut request = request.clone();
        if let Some(body) = inner.runtime.signed_before(&request) {
            request.body = body;
        }
        let signature = inner.sign_local(&request).map_err(hold_error)?;
        Ok((request.body, signature))
    }
}

#[cfg(any(test, feature = "mpc-test"))]
impl LocalInner {
    fn sign_local(&mut self, request: &SigningRequest) -> std::result::Result<Vec<u8>, Hold> {
        match self.runtime.gate(request)? {
            Gate::Replay { signature, .. } => return Ok(signature),
            Gate::Fresh => {}
        }
        let set: Vec<u8> = self
            .nodes
            .iter()
            .filter(|node| node.up)
            .map(|node| node.index())
            .take(threshold::THRESHOLD)
            .collect();
        if set.len() < threshold::THRESHOLD {
            self.runtime.hold(request, Hold::Quorum, &[]);
            return Err(Hold::Quorum);
        }
        let signed = if Envelope::is_envelope(&request.body) {
            super::ceremony::sign_set(
                &self.nodes,
                &request.venue_id,
                &request.token,
                &request.body,
                &set,
            )
        } else {
            threshold::sign_set(&mut self.nodes, request.request_id, &request.body, &set)
        };
        if let Some((signature, sites)) = signed {
            if super::ceremony::verify(
                &self.public,
                &request.venue_id,
                &request.token,
                &request.body,
                &signature,
            ) {
                self.runtime
                    .commit_signature(request, signature.clone(), &sites);
                return Ok(signature);
            }
        }
        self.runtime.hold(request, Hold::Quorum, &[]);
        Err(Hold::Quorum)
    }
}

#[cfg(any(test, feature = "mpc-test"))]
pub fn test_policy(token: &str, hot_per_tx: u128, hot_daily: u128, max_gas: u128) -> ClusterPolicy {
    ClusterPolicy {
        region: "vn".to_string(),
        paused: false,
        venue_id: "vn".to_string(),
        assets: vec![AssetCeiling {
            token: token.to_string(),
            hot_per_tx,
            hot_daily,
            warm_per_tx: hot_per_tx.saturating_mul(10).max(hot_per_tx),
            warm_daily: hot_daily.saturating_mul(2).max(hot_daily),
            max_gas,
            chain: Declaration::sim(),
        }],
        whitelist: BTreeSet::new(),
    }
}

/// Map a cluster refusal onto the signer error. The reason stays in the audit, not the error text.
#[cfg(any(test, feature = "mpc-test"))]
pub fn hold_error(hold: Hold) -> ExchangeError {
    log::warn!("mpc held signing reason={}", hold.reason());
    ExchangeError::MpcUnavailable
}

#[cfg(any(test, feature = "mpc-test"))]
pub fn load_policy_text(text: &str) -> std::result::Result<ClusterPolicy, String> {
    let file: PolicyFile = toml::from_str(text).map_err(|error| format!("mpc policy: {error}"))?;
    super::require_onshore_region(&file.region).map_err(|error| error.to_string())?;
    if file.venue_id != "vn" {
        return Err("mpc policy venue is not vn".to_string());
    }
    if file.assets.is_empty() {
        return Err("mpc policy has no asset ceiling".to_string());
    }
    cluster_policy(file)
}

/// Pause flags for a coordinator that reads ceilings from the staff book.
pub fn load_pause_text(text: &str) -> std::result::Result<ClusterPolicy, String> {
    let file: PauseFile = toml::from_str(text).map_err(|error| format!("mpc policy: {error}"))?;
    super::require_onshore_region(&file.region).map_err(|error| error.to_string())?;
    if file.venue_id != "vn" {
        return Err("mpc policy venue is not vn".to_string());
    }
    Ok(ClusterPolicy {
        region: file.region,
        paused: file.paused,
        venue_id: file.venue_id,
        assets: Vec::new(),
        whitelist: BTreeSet::new(),
    })
}

#[cfg(any(test, feature = "mpc-test"))]
fn cluster_policy(file: PolicyFile) -> std::result::Result<ClusterPolicy, String> {
    let mut assets = Vec::new();
    for asset in file.assets {
        let hot_per_tx = parse_atoms(&asset.hot_per_tx)?;
        let hot_daily = parse_atoms(&asset.hot_daily)?;
        let warm_per_tx = parse_atoms(&asset.warm_per_tx)?;
        let warm_daily = parse_atoms(&asset.warm_daily)?;
        let max_gas = parse_atoms(&asset.max_gas)?;
        if hot_per_tx == 0
            || hot_daily < hot_per_tx
            || warm_per_tx < hot_per_tx
            || warm_daily < warm_per_tx
            || max_gas == 0
        {
            return Err(format!("mpc ceiling for {} is not usable", asset.token));
        }
        let chain = Declaration::parse(
            asset.network.as_deref().unwrap_or("sim"),
            asset.network_id.as_deref().unwrap_or(""),
            asset.contract.as_deref(),
        )
        .map_err(|error| format!("mpc chain for {}: {error}", asset.token))?;
        if chain.adapter().is_err() {
            return Err(format!(
                "mpc has no adapter for the chain of {}",
                asset.token
            ));
        }
        assets.push(AssetCeiling {
            chain,
            token: asset.token,
            hot_per_tx,
            hot_daily,
            warm_per_tx,
            warm_daily,
            max_gas,
        });
    }
    Ok(ClusterPolicy {
        region: file.region,
        paused: file.paused,
        venue_id: file.venue_id,
        assets,
        whitelist: BTreeSet::new(),
    })
}

#[cfg(any(test, feature = "mpc-test"))]
pub fn load_whitelist_text(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect()
}

fn parse_atoms(text: &str) -> std::result::Result<u128, String> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("mpc amount is not a decimal integer".to_string());
    }
    text.parse()
        .map_err(|_| "mpc amount is not a decimal integer".to_string())
}

#[cfg(any(test, feature = "mpc-test"))]
#[derive(serde::Deserialize)]
struct PolicyFile {
    region: String,
    paused: bool,
    #[serde(default = "vn_venue")]
    venue_id: String,
    assets: Vec<AssetFile>,
}

#[derive(serde::Deserialize)]
struct PauseFile {
    region: String,
    paused: bool,
    #[serde(default = "vn_venue")]
    venue_id: String,
}

#[cfg(any(test, feature = "mpc-test"))]
#[derive(serde::Deserialize)]
struct AssetFile {
    token: String,
    hot_per_tx: String,
    hot_daily: String,
    warm_per_tx: String,
    warm_daily: String,
    max_gas: String,
    network: Option<String>,
    network_id: Option<String>,
    contract: Option<String>,
}

fn vn_venue() -> String {
    "vn".to_string()
}

/// Restore idempotency rows. Lines that are not signature records are skipped.
pub fn restore_records(runtime: &mut Runtime, text: &str) -> std::result::Result<(), String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let row: StateLine = serde_json::from_str(line).map_err(|error| error.to_string())?;
        let signature = hex::decode(&row.signature_hex).map_err(|error| error.to_string())?;
        runtime
            .records
            .entry((row.kind, row.subject_id))
            .or_default()
            .push(SignedRecord {
                nonce: row.nonce,
                body_hash: row.body_sha256,
                signature,
                participants: row.participants,
                token: row.token,
                tier: row.tier,
                amount: parse_atoms(&row.amount)?,
                day: row.day,
                body: row
                    .body_hex
                    .map(hex::decode)
                    .transpose()
                    .map_err(|error| error.to_string())?,
            });
    }
    Ok(())
}

pub fn state_line(request: &SigningRequest, signature: &[u8], participants: &[String]) -> String {
    let kind = match request.kind {
        SignKind::Withdrawal => 1,
        SignKind::WalletTransfer => 2,
    };
    let mut line = serde_json::json!({
        "kind": kind,
        "subject_id": request.subject_id,
        "nonce": request.nonce,
        "body_sha256": body_hash(&request.body),
        "signature_hex": hex::encode(signature),
        "participants": participants,
        "token": request.token,
        "tier": request.tier,
        "amount": request.amount.to_string(),
        "day": today(),
    });
    if Envelope::is_envelope(&request.body) {
        line["body_hex"] = hex::encode(&request.body).into();
    }
    line.to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::custody::chain;
    use crate::custody::signer::{SignKind, SigningRequest};

    fn withdrawal(dest: &str, amount: u128, nonce: i64, subject: Uuid) -> SigningRequest {
        let attempt = Uuid::new_v4();
        let body = chain::withdrawal_body(attempt, "from-hot", dest, amount, 1, nonce);
        SigningRequest {
            request_id: Uuid::new_v4(),
            subject_id: subject,
            attempt_id: attempt,
            venue_id: "vn".into(),
            token: "BASE".into(),
            tier: "hot".into(),
            from: "from-hot".into(),
            destination: dest.into(),
            amount,
            gas: 1,
            nonce,
            kind: SignKind::Withdrawal,
            body,
        }
    }

    #[test]
    fn one_node_down_still_signs_and_two_down_holds() {
        let cluster = LocalCluster::deal(test_policy("BASE", 100, 150, 10));
        let missing = withdrawal("not-listed", 10, 0, Uuid::new_v4());
        assert_eq!(cluster.sign_local(&missing), Err(Hold::Whitelist));

        cluster.allow("dest-a");
        let mut tampered = withdrawal("dest-a", 10, 0, Uuid::new_v4());
        tampered.body.push(b'x');
        assert_eq!(cluster.sign_local(&tampered), Err(Hold::Body));
        let over = withdrawal("dest-a", 101, 0, Uuid::new_v4());
        assert_eq!(cluster.sign_local(&over), Err(Hold::Limit));
        let mut foreign = withdrawal("dest-a", 10, 0, Uuid::new_v4());
        foreign.venue_id = "sg".into();
        assert_eq!(cluster.sign_local(&foreign), Err(Hold::Venue));

        let subject = Uuid::new_v4();
        let first = withdrawal("dest-a", 100, 0, subject);
        let signature = cluster.sign_local(&first).expect("first sign");
        assert_eq!(signature.len(), 65);
        assert_eq!(cluster.sign_local(&first).expect("replay"), signature);

        let mut swapped = first.clone();
        swapped.request_id = Uuid::new_v4();
        swapped.amount = 40;
        swapped.body = chain::withdrawal_body(
            swapped.attempt_id,
            &swapped.from,
            &swapped.destination,
            40,
            swapped.gas,
            swapped.nonce,
        );
        assert_eq!(cluster.sign_local(&swapped), Err(Hold::Conflict));

        let daily = withdrawal("dest-a", 60, 0, Uuid::new_v4());
        assert_eq!(cluster.sign_local(&daily), Err(Hold::Limit));

        cluster.stop(1);
        let failover = withdrawal("dest-a", 20, 0, Uuid::new_v4());
        assert!(cluster.sign_local(&failover).is_ok());
        cluster.stop(2);
        let held = withdrawal("dest-a", 10, 0, Uuid::new_v4());
        assert_eq!(cluster.sign_local(&held), Err(Hold::Quorum));

        let audit = cluster.audit_text();
        assert!(audit.contains("quorum"));
        assert!(audit.contains("idempotent"));
        assert!(audit.contains("vn-hcm-2"));
        assert!(!audit.contains("dest-a"));
        assert!(!audit.contains(&hex::encode(&signature)));
        for share in cluster.share_hexes() {
            assert!(!audit.contains(&share), "audit leaked a share");
        }
    }

    #[test]
    fn pause_and_a_bad_transfer_hold() {
        let mut policy = test_policy("BASE", 100, 200, 10);
        policy.paused = true;
        let paused = LocalCluster::deal(policy);
        paused.allow("dest-a");
        assert_eq!(
            paused.sign_local(&withdrawal("dest-a", 10, 0, Uuid::new_v4())),
            Err(Hold::Paused)
        );

        let cluster = LocalCluster::deal(test_policy("BASE", 100, 200, 10));
        let pause = std::env::temp_dir().join(format!("mpc-pause-{}", Uuid::new_v4()));
        std::fs::write(&pause, b"1").expect("pause file");
        cluster.set_pause_path(&pause);
        cluster.allow("dest-a");
        assert_eq!(
            cluster.sign_local(&withdrawal("dest-a", 10, 0, Uuid::new_v4())),
            Err(Hold::Paused)
        );
        let _ = std::fs::remove_file(&pause);

        let open = LocalCluster::deal(test_policy("BASE", 100, 200, 10));
        open.allow("cold-addr");
        let id = Uuid::new_v4();
        let mut transfer = SigningRequest {
            request_id: Uuid::new_v4(),
            subject_id: id,
            attempt_id: id,
            venue_id: "vn".into(),
            token: "BASE".into(),
            tier: "hot".into(),
            from: "from-hot".into(),
            destination: "cold-addr".into(),
            amount: 10,
            gas: 1,
            nonce: 0,
            kind: SignKind::WalletTransfer,
            body: chain::wallet_transfer_body(id, "from-hot", "cold-addr", 10),
        };
        assert_eq!(open.sign_local(&transfer), Err(Hold::Tier));
        transfer.gas = 0;
        assert!(open.sign_local(&transfer).is_ok());
    }

    pub(crate) fn chain_request(envelope: &Envelope) -> SigningRequest {
        SigningRequest {
            request_id: Uuid::new_v4(),
            subject_id: envelope.id,
            attempt_id: envelope.id,
            venue_id: "vn".into(),
            token: "BASE".into(),
            tier: "hot".into(),
            from: envelope.from.clone(),
            destination: envelope.to.clone(),
            amount: envelope.amount,
            gas: envelope.fee,
            nonce: 0,
            kind: SignKind::Withdrawal,
            body: envelope.encode(),
        }
    }

    #[test]
    fn real_chain_bodies_follow_the_coordinators_declaration() {
        use crate::custody::mpc::ceremony::tests::sample;
        let declaration = Declaration::parse("bitcoin", "bitcoin-regtest", None).unwrap();
        let mut policy = test_policy("BASE", 100_000, 500_000, 5_000);
        policy.assets[0].chain = declaration.clone();
        let cluster = LocalCluster::deal(policy);
        let public = cluster.public_key();
        let envelope = sample(&public, &declaration, "tier/hot", Uuid::new_v4());
        cluster.allow(&envelope.to);

        let mut other_chain = envelope.clone();
        other_chain.network_id = "bitcoin-signet".into();
        assert_eq!(
            cluster.sign_local(&chain_request(&other_chain)),
            Err(Hold::Body)
        );
        let mut tampered = chain_request(&envelope);
        tampered.amount += 1;
        assert_eq!(cluster.sign_local(&tampered), Err(Hold::Body));
        for tier in ["tier/cold", "tier/treasury", "tier/warm"] {
            let bad = sample(&public, &declaration, tier, Uuid::new_v4());
            assert_eq!(cluster.sign_local(&chain_request(&bad)), Err(Hold::Tier));
        }
        cluster.allow("dest-a");
        assert_eq!(
            cluster.sign_local(&withdrawal("dest-a", 10, 0, Uuid::new_v4())),
            Err(Hold::Body)
        );
        let signature = cluster
            .sign_local(&chain_request(&envelope))
            .expect("signs");
        assert_eq!(signature.len(), 128);
        let mut rebuilt = envelope.clone();
        if let crate::custody::adapter::envelope::Funding::Bitcoin { inputs } = &mut rebuilt.funding
        {
            inputs.reverse();
        }
        let inner = cluster.inner.lock().unwrap();
        assert_eq!(
            inner.runtime.signed_before(&chain_request(&rebuilt)),
            Some(envelope.encode())
        );
        rebuilt.amount += 1;
        assert_eq!(inner.runtime.signed_before(&chain_request(&rebuilt)), None);
        drop(inner);

        let master = keys::decode_point(&public).unwrap();
        let mut internal = sample(&public, &declaration, "tier/hot", Uuid::new_v4());
        internal.to = declaration
            .derive(&master, "vn", "BASE", &KeyPath::Tier("cold"))
            .unwrap();
        cluster.allow(&internal.to);
        assert_eq!(
            cluster.sign_local(&chain_request(&internal)),
            Err(Hold::Body)
        );
        internal.to_path = Some("tier/cold".into());
        let mut transfer = chain_request(&internal);
        transfer.kind = SignKind::WalletTransfer;
        assert!(cluster.sign_local(&transfer).is_ok());
    }

    #[test]
    fn shipped_policy_is_paused_with_a_one_atom_ceiling() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/mpc");
        let policy = load_pause_text(&std::fs::read_to_string(root.join("policy.toml")).unwrap())
            .expect("policy");
        assert!(policy.paused);
        assert_eq!(policy.venue_id, "vn");
        assert!(policy.assets.is_empty());
        assert!(
            load_whitelist_text(&std::fs::read_to_string(root.join("whitelist")).unwrap())
                .is_empty()
        );
        let foreign = r#"
region = "us-east-1"
paused = true
venue_id = "vn"
[[assets]]
token = "BASE"
hot_per_tx = "1"
hot_daily = "1"
warm_per_tx = "1"
warm_daily = "1"
max_gas = "1"
"#;
        assert!(load_policy_text(foreign).is_err());
    }
}

#[derive(serde::Deserialize)]
struct StateLine {
    kind: u8,
    subject_id: Uuid,
    nonce: i64,
    body_sha256: String,
    signature_hex: String,
    participants: Vec<String>,
    token: String,
    tier: String,
    amount: String,
    day: String,
    body_hex: Option<String>,
}
