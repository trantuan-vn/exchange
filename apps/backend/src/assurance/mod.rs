//! Append-only audit for Vault, KMS, HSM, MPC, and approval.
//!
//! Writers insert. They do not update or delete. Erase is a separate
//! dual-control operation: two different operators, and it leaves an
//! `audit_erasure` row. The database role that may call the erase function
//! is `exchange_audit_erase`. Application workloads do not use that role.
//!
//! Lines never carry a secret, a key share, a seed, or a signature.
//! A failed sink refuses the sensitive operation. It does not fall back to an
//! offshore signer.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

const SPIKE_LIMIT: u32 = 32;

const FORBIDDEN: &[&str] = &[
    "turnkey",
    "password",
    "begin private",
    "hvs.",
    "sk-",
    "mnemonic",
    "share=",
    "fireblocks",
    "dfns",
    "bitgo",
    "cobo",
    "copper",
    "private_key",
    "key_share",
];

const CONFIG_FILES: &[&str] = &[
    "deploy/vault/local.hcl",
    "deploy/vault/policies/backend.hcl",
    "deploy/vault/policies/signer.hcl",
    "deploy/vault/policies/custodyd.hcl",
    "deploy/vault/policies/fiatd.hcl",
    "deploy/vault/policies/init.hcl",
    "deploy/vault/policies/migrate.hcl",
    "deploy/vault/policies/staff.hcl",
    "deploy/mpc/policy.toml",
    "deploy/mpc/whitelist",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Rejected,
    Sink,
    DualControl,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected => write!(f, "security audit rejected"),
            Self::Sink => write!(f, "security audit sink failed"),
            Self::DualControl => write!(f, "security audit erase needs two operators"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Vault,
    Kms,
    Hsm,
    Mpc,
    Approval,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Self::Vault => "vault",
            Self::Kms => "kms",
            Self::Hsm => "hsm",
            Self::Mpc => "mpc",
            Self::Approval => "approval",
        }
    }

    fn parse(value: &str) -> Result<Self, Error> {
        match value {
            "vault" => Ok(Self::Vault),
            "kms" => Ok(Self::Kms),
            "hsm" => Ok(Self::Hsm),
            "mpc" => Ok(Self::Mpc),
            "approval" => Ok(Self::Approval),
            _ => Err(Error::Rejected),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    PolicyChange,
    ParticipantDown,
    AuditInterrupted,
    SigningSpike,
}

impl AlertKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PolicyChange => "policy_change",
            Self::ParticipantDown => "participant_down",
            Self::AuditInterrupted => "audit_interrupted",
            Self::SigningSpike => "signing_spike",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub kind: AlertKind,
    pub source: Source,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    source: Source,
    action: String,
    subject: String,
    result: String,
}

impl Event {
    pub fn try_new(
        source: Source,
        action: &str,
        subject: &str,
        result: &str,
    ) -> Result<Self, Error> {
        if !token(action, false) || !token(subject, true) || !token(result, false) {
            return Err(Error::Rejected);
        }
        let event = Self {
            source,
            action: action.to_string(),
            subject: subject.to_string(),
            result: result.to_string(),
        };
        if forbidden(&event.rendered(0)) {
            return Err(Error::Rejected);
        }
        Ok(event)
    }

    fn rendered(&self, seq: u64) -> String {
        format!(
            r#"{{"seq":{seq},"source":"{}","action":"{}","subject":"{}","result":"{}"}}"#,
            self.source.as_str(),
            self.action,
            self.subject,
            self.result
        )
    }
}

#[derive(Clone)]
struct Row {
    seq: u64,
    event: Event,
    erasure: bool,
}

/// In-memory pipeline. Append and read only. Erase is [`erase`], which needs
/// two operators and is not a method on this type.
pub struct Pipeline {
    rows: Vec<Row>,
    alerts: Vec<Alert>,
    next_seq: u64,
    sign_ok: u32,
    spike_limit: u32,
    sink_open: bool,
    paused: bool,
}

impl Pipeline {
    pub fn new() -> Self {
        Self::with_spike_limit(SPIKE_LIMIT)
    }

    pub fn with_spike_limit(spike_limit: u32) -> Self {
        Self {
            rows: Vec::new(),
            alerts: Vec::new(),
            next_seq: 1,
            sign_ok: 0,
            spike_limit,
            sink_open: true,
            paused: false,
        }
    }

    pub fn append(&mut self, event: Event) -> Result<u64, Error> {
        if !self.sink_open {
            self.paused = true;
            self.alerts.push(Alert {
                kind: AlertKind::AuditInterrupted,
                source: event.source,
                subject: event.subject,
            });
            return Err(Error::Sink);
        }
        if event.action == "custody_compromise" {
            self.paused = true;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        if counts_as_sign_ok(&event) {
            self.sign_ok = self.sign_ok.saturating_add(1);
            if self.sign_ok == self.spike_limit {
                self.alerts.push(Alert {
                    kind: AlertKind::SigningSpike,
                    source: event.source,
                    subject: event.subject.clone(),
                });
            }
        }
        if event.action == "policy_change" {
            self.alerts.push(Alert {
                kind: AlertKind::PolicyChange,
                source: event.source,
                subject: event.subject.clone(),
            });
        }
        if event.action == "participant_down" {
            self.alerts.push(Alert {
                kind: AlertKind::ParticipantDown,
                source: event.source,
                subject: event.subject.clone(),
            });
        }
        let erasure = event.action == "audit_erasure";
        self.rows.push(Row {
            seq,
            event,
            erasure,
        });
        Ok(seq)
    }

    pub fn break_sink(&mut self) {
        self.sink_open = false;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn alerts(&self) -> &[Alert] {
        &self.alerts
    }

    pub fn lines(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|row| row.event.rendered(row.seq))
            .collect()
    }

    fn take(&mut self, seq: u64) -> Result<Row, Error> {
        let index = self
            .rows
            .iter()
            .position(|row| row.seq == seq)
            .ok_or(Error::DualControl)?;
        if self.rows[index].erasure {
            return Err(Error::DualControl);
        }
        Ok(self.rows.remove(index))
    }
}

impl Default for Pipeline {
    fn default() -> Self {
        Self::new()
    }
}

/// Two different operator ids. One person cannot construct a usable grant.
pub struct EraseGrant {
    a: String,
    b: String,
}

impl EraseGrant {
    pub fn dual(a: &str, b: &str) -> Result<Self, Error> {
        if a.is_empty() || b.is_empty() || a == b || forbidden(a) || forbidden(b) {
            return Err(Error::DualControl);
        }
        if !token(a, false) || !token(b, false) {
            return Err(Error::DualControl);
        }
        Ok(Self {
            a: a.to_string(),
            b: b.to_string(),
        })
    }
}

/// Delete one row and append an erasure record. The erasure record itself
/// cannot be deleted. Callers that only hold a [`Pipeline`] cannot do this.
pub fn erase(pipeline: &mut Pipeline, grant: &EraseGrant, seq: u64) -> Result<u64, Error> {
    if grant.a == grant.b {
        return Err(Error::DualControl);
    }
    pipeline.take(seq)?;
    let subject = seq.to_string();
    let event = Event::try_new(Source::Approval, "audit_erasure", &subject, "ok")?;
    pipeline.append(event)
}

pub fn accept_vault_line(line: &str) -> Result<(), Error> {
    let event = parse_vault_line(line)?;
    write_configured(event)
}

pub fn accept_mpc_line(line: &str) -> Result<(), Error> {
    let event = parse_mpc_line(line)?;
    write_configured(event)
}

pub fn accept_kms(action: &str, key_id: &str, result: &str) -> Result<(), Error> {
    let event = Event::try_new(Source::Kms, action, key_id, result)?;
    write_configured(event)
}

pub fn accept_hsm(action: &str, key_id: &str, result: &str) -> Result<(), Error> {
    let event = Event::try_new(Source::Hsm, action, key_id, result)?;
    write_configured(event)
}

fn write_configured(event: Event) -> Result<(), Error> {
    let Some(audit) = std::env::var("SECURITY_AUDIT_FILE")
        .ok()
        .filter(|value| !value.is_empty())
    else {
        return Ok(());
    };
    let audit = PathBuf::from(audit);
    let alerts = std::env::var("SECURITY_ALERT_FILE")
        .ok()
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| alert_path(&audit));
    append_files(&audit, &alerts, &event, SPIKE_LIMIT).map(|_| ())
}

pub fn append_files(
    audit: &Path,
    alerts: &Path,
    event: &Event,
    spike_limit: u32,
) -> Result<(), Error> {
    let prior = sign_ok_count(audit);
    let seq = prior_lines(audit) + 1;
    let line = event.rendered(seq);
    if forbidden(&line) {
        return Err(Error::Rejected);
    }
    if append_line(audit, &line).is_err() {
        let alert = Alert {
            kind: AlertKind::AuditInterrupted,
            source: event.source,
            subject: event.subject.clone(),
        };
        let _ = append_line(alerts, &render_alert(&alert));
        return Err(Error::Sink);
    }
    for kind in classify(event, prior, spike_limit) {
        let alert = Alert {
            kind,
            source: event.source,
            subject: event.subject.clone(),
        };
        append_line(alerts, &render_alert(&alert))?;
    }
    Ok(())
}

pub fn pause_signing_at(path: &Path, reason: &str) -> Result<(), Error> {
    if !matches!(reason, "audit" | "custody" | "operator") {
        return Err(Error::Rejected);
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|_| Error::Sink)?;
        }
    }
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|_| Error::Sink)?;
    writeln!(file, "paused\n{reason}").map_err(|_| Error::Sink)?;
    Ok(())
}

pub fn pause_signing_if_configured(reason: &str) {
    let Ok(path) = std::env::var("SIGNING_PAUSE_FILE") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let _ = pause_signing_at(Path::new(&path), reason);
}

pub fn signing_blocked_at(path: &Path) -> bool {
    path.exists()
}

/// True when `SIGNING_PAUSE_FILE` is set and that file exists.
pub fn signing_blocked() -> bool {
    match std::env::var("SIGNING_PAUSE_FILE") {
        Ok(path) if !path.is_empty() => signing_blocked_at(Path::new(&path)),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    VaultQuorum,
    KmsDown,
    HsmDown,
    MpcBelowThreshold,
    AuditPipeline,
    CustodyCompromise,
}

pub fn loss_decision(loss: Loss) -> &'static str {
    match loss {
        Loss::VaultQuorum => "stop-new-secrets;keep-lease;no-hardcoded-fallback;no-offshore-vault",
        Loss::KmsDown => "stop-key-ops;keep-ciphertext;no-kek-export",
        Loss::HsmDown => "fail-closed;no-key-file;no-offshore-hsm",
        Loss::MpcBelowThreshold => "hold-approved;no-offshore-signer",
        Loss::AuditPipeline => "pause-sensitive-ops;no-disable-sink",
        Loss::CustodyCompromise => "pause-signing;preserve-audit;no-offshore-signer",
    }
}

#[derive(Clone, Copy)]
pub struct Acceptance {
    pub item: &'static str,
    pub harness: bool,
    pub production: bool,
    pub note: &'static str,
}

const ACCEPTANCE: &[Acceptance] = &[
    Acceptance {
        item: "workload identity and policy",
        harness: true,
        production: false,
        note: "AppRole on the local Vault. Production identity is not issued here.",
    },
    Acceptance {
        item: "no production secrets in source, image, or CI",
        harness: true,
        production: true,
        note: "Secret scan is in CI. Production values are not in git.",
    },
    Acceptance {
        item: "rotation tested within an accepted window",
        harness: true,
        production: false,
        note: "Envelope rotation is tested. No numeric interruption window is chosen.",
    },
    Acceptance {
        item: "audit evidence for sensitive ops, signing audit in Vietnam",
        harness: true,
        production: false,
        note: "Append-only table and local file. No production SIEM yet.",
    },
    Acceptance {
        item: "KMS/HSM backup and recovery tested onshore",
        harness: false,
        production: false,
        note: "No HSM device. Backup restore is not claimed.",
    },
    Acceptance {
        item: "MPC policy, approval, pause, quorum, runbook, no Turnkey",
        harness: true,
        production: false,
        note: "Local 2-of-3 and the runbook. The production TSS engine is not chosen.",
    },
    Acceptance {
        item: "Vietnam frontend has no Turnkey",
        harness: true,
        production: true,
        note: "Passkey plus server session.",
    },
    Acceptance {
        item: "loss of service, participant, and audit tested without offshore failover",
        harness: true,
        production: false,
        note: "Covered in process tests. Not exercised on production infrastructure.",
    },
    Acceptance {
        item: "independent security review before production",
        harness: false,
        production: false,
        note: "No independent review is in the repo.",
    },
];

pub fn acceptance() -> &'static [Acceptance] {
    ACCEPTANCE
}

/// Bảo mật 6 stays open while any 15.1 item is unmet for the local harness.
pub fn security_6_closed() -> bool {
    acceptance().iter().all(|item| item.harness)
}

pub struct DrillReport {
    pub region: &'static str,
    pub files: usize,
    pub needs_turnkey: bool,
}

/// Copy Vault and MPC configuration into `dest` and refuse an offshore signer.
/// Does not copy `data/vault` or `data/mpc`.
pub fn drill_onshore_config(dest: &Path) -> Result<DrillReport, String> {
    if dest.as_os_str().is_empty() {
        return Err("drill destination is empty".to_string());
    }
    let rendered = dest.to_string_lossy().to_ascii_lowercase();
    if rendered.contains("turnkey") {
        return Err("drill destination names an offshore vendor".to_string());
    }
    let root = repo_root();
    std::fs::create_dir_all(dest).map_err(|error| error.to_string())?;
    for relative in CONFIG_FILES {
        let from = root.join(relative);
        let to = dest.join(relative);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::copy(&from, &to).map_err(|error| format!("{relative}: {error}"))?;
    }
    std::fs::write(dest.join("region"), "vn\n").map_err(|error| error.to_string())?;
    scan_tree(dest)?;
    let package = std::fs::read_to_string(root.join("apps/frontend/package.json"))
        .map_err(|error| error.to_string())?;
    if mentions_offshore(&package) {
        return Err("frontend package still names an offshore custody sdk".to_string());
    }
    Ok(DrillReport {
        region: "vn",
        files: CONFIG_FILES.len(),
        needs_turnkey: false,
    })
}

pub async fn insert_row<'e, E>(
    executor: E,
    source: &str,
    action: &str,
    subject: &str,
    result: &str,
    actor: Option<&str>,
) -> Result<(), sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let parsed = Source::parse(source).map_err(|_| protocol())?;
    Event::try_new(parsed, action, subject, result).map_err(|_| protocol())?;
    let detail = match actor {
        Some(actor) => {
            uuid::Uuid::parse_str(actor).map_err(|_| protocol())?;
            format!(r#"{{"actor":"{actor}"}}"#)
        }
        None => "{}".to_string(),
    };
    sqlx::query(
        "INSERT INTO security_audit (source, action, subject, result, detail)
         VALUES ($1, $2, $3, $4, $5::jsonb)",
    )
    .bind(source)
    .bind(action)
    .bind(subject)
    .bind(result)
    .bind(detail)
    .execute(executor)
    .await?;
    Ok(())
}

fn protocol() -> sqlx::Error {
    sqlx::Error::Protocol("security audit rejected".into())
}

fn parse_vault_line(line: &str) -> Result<Event, Error> {
    if forbidden(line) {
        return Err(Error::Rejected);
    }
    if let Some(rest) = line.strip_prefix("secret read path=") {
        let (path, result) = rest.split_once(" result=").ok_or(Error::Rejected)?;
        return Event::try_new(Source::Vault, "secret_read", path, result);
    }
    if let Some(rest) = line.strip_prefix("vault policy_change path=") {
        let (path, result) = rest.split_once(" result=").ok_or(Error::Rejected)?;
        return Event::try_new(Source::Vault, "policy_change", path, result);
    }
    if let Some(result) = line.strip_prefix("vault auth result=") {
        return Event::try_new(Source::Vault, "auth", "auth", result);
    }
    if let Some(result) = line.strip_prefix("vault seal result=") {
        return Event::try_new(Source::Vault, "seal", "seal", result);
    }
    Err(Error::Rejected)
}

fn parse_mpc_line(line: &str) -> Result<Event, Error> {
    if forbidden(line) {
        return Err(Error::Rejected);
    }
    let request_id = json_field(line, "request_id").ok_or(Error::Rejected)?;
    let reason = json_field(line, "reason").ok_or(Error::Rejected)?;
    let outcome = json_field(line, "outcome").ok_or(Error::Rejected)?;
    let action = if reason == "quorum" {
        "participant_down"
    } else {
        "sign"
    };
    Event::try_new(Source::Mpc, action, request_id, outcome)
}

fn json_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pattern = format!("\"{key}\":\"");
    let start = line.find(&pattern)? + pattern.len();
    let rest = line.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end)
}

fn classify(event: &Event, prior_sign_ok: u32, spike_limit: u32) -> Vec<AlertKind> {
    let mut kinds = Vec::new();
    if event.action == "policy_change" {
        kinds.push(AlertKind::PolicyChange);
    }
    if event.action == "participant_down" {
        kinds.push(AlertKind::ParticipantDown);
    }
    if counts_as_sign_ok(event) && prior_sign_ok.saturating_add(1) == spike_limit {
        kinds.push(AlertKind::SigningSpike);
    }
    kinds
}

fn counts_as_sign_ok(event: &Event) -> bool {
    event.action == "sign" && (event.result == "ok" || event.result == "signed")
}

fn render_alert(alert: &Alert) -> String {
    format!(
        r#"{{"alert":"{}","source":"{}","subject":"{}"}}"#,
        alert.kind.as_str(),
        alert.source.as_str(),
        alert.subject
    )
}

fn alert_path(audit: &Path) -> PathBuf {
    let name = audit
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("audit");
    audit.with_file_name(format!("{name}.alerts"))
}

fn prior_lines(path: &Path) -> u64 {
    std::fs::read_to_string(path)
        .map(|text| text.lines().filter(|line| !line.is_empty()).count() as u64)
        .unwrap_or(0)
}

fn sign_ok_count(path: &Path) -> u32 {
    std::fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .filter(|line| {
                    line.contains("\"action\":\"sign\"")
                        && (line.contains("\"result\":\"ok\"")
                            || line.contains("\"result\":\"signed\""))
                })
                .count() as u32
        })
        .unwrap_or(0)
}

fn append_line(path: &Path, line: &str) -> Result<(), Error> {
    if line.contains('\n') || forbidden(line) {
        return Err(Error::Rejected);
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|_| Error::Sink)?;
        }
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|_| Error::Sink)?;
    writeln!(file, "{line}").map_err(|_| Error::Sink)?;
    Ok(())
}

fn token(value: &str, slash: bool) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || byte == b'-'
                || byte == b'_'
                || byte == b'.'
                || byte == b':'
                || (slash && byte == b'/')
        })
}

fn forbidden(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    FORBIDDEN.iter().any(|needle| lower.contains(needle))
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scan_tree(root: &Path) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let body = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
            if mentions_offshore(&body) {
                return Err(format!(
                    "{} names an offshore custody vendor",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

fn mentions_offshore(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "turnkey",
        "@turnkey",
        "fireblocks",
        "dfns",
        "bitgo",
        "cobo",
        "copper",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(source: Source, action: &str, subject: &str, result: &str) -> Event {
        Event::try_new(source, action, subject, result).expect("event")
    }

    #[test]
    fn four_sources_append_and_a_writer_cannot_erase_alone() {
        let mut pipeline = Pipeline::new();
        pipeline
            .append(event(
                Source::Vault,
                "secret_read",
                "kv/data/cex/infrastructure/postgres",
                "ok",
            ))
            .unwrap();
        pipeline
            .append(event(Source::Kms, "wrap", "pii-field-encryption", "ok"))
            .unwrap();
        pipeline
            .append(event(Source::Hsm, "wrap", "totp-seed-encryption", "ok"))
            .unwrap();
        pipeline
            .append(event(Source::Mpc, "sign", "req-1", "signed"))
            .unwrap();
        let approval = pipeline
            .append(event(
                Source::Approval,
                "withdrawal_approve",
                "11111111-1111-1111-1111-111111111111",
                "approved",
            ))
            .unwrap();
        let lines = pipeline.lines().join("\n");
        assert!(lines.contains("vault"));
        assert!(lines.contains("pii-field-encryption"));
        assert!(lines.contains("totp-seed-encryption"));
        assert!(!lines.contains("share="));
        assert!(EraseGrant::dual("op-a", "op-a").is_err());
        let grant = EraseGrant::dual("op-a", "op-b").unwrap();
        let erasure = erase(&mut pipeline, &grant, approval).unwrap();
        assert!(pipeline
            .lines()
            .iter()
            .any(|line| line.contains("audit_erasure")));
        assert!(erase(&mut pipeline, &grant, erasure).is_err());
    }

    #[test]
    fn alerts_fire_for_policy_participant_spike_and_a_broken_sink() {
        let mut pipeline = Pipeline::with_spike_limit(2);
        pipeline
            .append(event(Source::Vault, "policy_change", "kv/cex/iam", "ok"))
            .unwrap();
        pipeline
            .append(event(Source::Mpc, "participant_down", "req-2", "held"))
            .unwrap();
        pipeline
            .append(event(Source::Mpc, "sign", "req-3", "signed"))
            .unwrap();
        pipeline
            .append(event(Source::Mpc, "sign", "req-4", "signed"))
            .unwrap();
        let kinds: Vec<_> = pipeline.alerts().iter().map(|alert| alert.kind).collect();
        assert!(kinds.contains(&AlertKind::PolicyChange));
        assert!(kinds.contains(&AlertKind::ParticipantDown));
        assert!(kinds.contains(&AlertKind::SigningSpike));
        pipeline.break_sink();
        let error = pipeline
            .append(event(Source::Kms, "unwrap", "pii-field-encryption", "ok"))
            .unwrap_err();
        assert_eq!(error, Error::Sink);
        assert!(pipeline.is_paused());
        assert!(pipeline
            .alerts()
            .iter()
            .any(|alert| alert.kind == AlertKind::AuditInterrupted));
        assert!(!pipeline.lines().iter().any(|line| line.contains("unwrap")));
    }

    #[test]
    fn compromise_pauses_and_loss_decisions_stay_onshore() {
        let mut pipeline = Pipeline::new();
        pipeline
            .append(event(
                Source::Mpc,
                "custody_compromise",
                "cluster",
                "paused",
            ))
            .unwrap();
        assert!(pipeline.is_paused());
        for loss in [
            Loss::VaultQuorum,
            Loss::KmsDown,
            Loss::HsmDown,
            Loss::MpcBelowThreshold,
            Loss::AuditPipeline,
            Loss::CustodyCompromise,
        ] {
            let decision = loss_decision(loss);
            assert!(!decision.contains("turnkey"), "{decision}");
            assert!(!decision.contains("fireblocks"), "{decision}");
        }
        assert!(loss_decision(Loss::CustodyCompromise).contains("pause-signing"));
        assert!(loss_decision(Loss::MpcBelowThreshold).contains("no-offshore-signer"));
        assert!(loss_decision(Loss::VaultQuorum).contains("no-hardcoded-fallback"));
    }

    #[test]
    fn rejects_a_secret_and_parses_vault_and_mpc_lines() {
        assert!(Event::try_new(Source::Vault, "secret_read", "kv/cex", "password=no").is_err());
        let vault =
            parse_vault_line("secret read path=kv/data/cex/infrastructure/postgres result=deny")
                .unwrap();
        assert_eq!(vault.result, "deny");
        let changed = parse_vault_line("vault policy_change path=auth/approle result=ok").unwrap();
        assert_eq!(changed.action, "policy_change");
        let mpc = parse_mpc_line(
            r#"{"request_id":"req-9","subject_id":"sub","policy":"deny","reason":"quorum","participants":"vn-han-1","outcome":"held"}"#,
        )
        .unwrap();
        assert_eq!(mpc.action, "participant_down");
        assert!(
            parse_mpc_line(r#"{"request_id":"req","reason":"ok","outcome":"share=ff"}"#).is_err()
        );
    }

    #[test]
    fn file_is_append_only_and_pause_file_blocks_signing() {
        let dir = std::env::temp_dir().join(format!("assurance-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let audit = dir.join("audit");
        let alerts = dir.join("alerts");
        let first = event(Source::Mpc, "sign", "req-a", "signed");
        append_files(&audit, &alerts, &first, 2).unwrap();
        let second = event(Source::Vault, "policy_change", "kv/cex", "ok");
        append_files(&audit, &alerts, &second, 2).unwrap();
        let body = std::fs::read_to_string(&audit).unwrap();
        assert!(body.lines().count() >= 2);
        assert!(!body.contains("turnkey"));
        let alert_body = std::fs::read_to_string(&alerts).unwrap();
        assert!(alert_body.contains("policy_change"));
        let broken = append_files(&dir, &alerts, &first, 2);
        assert_eq!(broken.unwrap_err(), Error::Sink);
        let pause = dir.join("pause");
        pause_signing_at(&pause, "custody").unwrap();
        assert!(signing_blocked_at(&pause));
        let text = std::fs::read_to_string(&pause).unwrap();
        assert!(text.contains("custody"));
        assert!(!text.contains("turnkey"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn onshore_drill_restores_config_without_turnkey() {
        let dest = std::env::temp_dir().join(format!("assurance-drill-{}", uuid::Uuid::new_v4()));
        let report = drill_onshore_config(&dest).unwrap();
        assert_eq!(report.region, "vn");
        assert!(!report.needs_turnkey);
        assert!(report.files >= 8);
        let region = std::fs::read_to_string(dest.join("region")).unwrap();
        assert_eq!(region, "vn\n");
        let policy = std::fs::read_to_string(dest.join("deploy/mpc/policy.toml")).unwrap();
        assert!(policy.contains("paused = true"));
        assert!(dest.join("deploy/vault/policies/signer.hcl").is_file());
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn acceptance_is_not_closed() {
        assert!(!security_6_closed());
        let hsm = acceptance()
            .iter()
            .find(|item| item.item.contains("HSM"))
            .unwrap();
        assert!(!hsm.harness);
        assert!(!hsm.production);
        let review = acceptance()
            .iter()
            .find(|item| item.item.contains("independent"))
            .unwrap();
        assert!(!review.harness);
        assert!(!review.production);
        let frontend = acceptance()
            .iter()
            .find(|item| item.item.starts_with("Vietnam frontend"))
            .unwrap();
        assert!(frontend.harness);
        assert!(frontend.production);
    }
}
