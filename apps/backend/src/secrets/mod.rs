//! Workload secrets for the Vietnam venue.
//!
//! HashiCorp Vault (self-hosted) is the only production backend. Each binary
//! logs in as its own workload and reads only the paths in its policy.
//! The in-process simulator used by tests has the same paths, the same
//! fail-closed policy, and audit records without values.
//!
//! Host and port are not secrets. They change between the compose network and
//! the host, so they stay in the process environment. User, password, and
//! database name come from Vault.

mod sim;
mod transit;
mod vault;

pub mod renewer;

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

#[cfg(test)]
use sim::SimVault;
use vault::VaultClient;

pub const POSTGRES: &str = "kv/data/cex/infrastructure/postgres";
pub const CLICKHOUSE: &str = "kv/data/cex/infrastructure/clickhouse";
pub const PII: &str = "kv/data/cex/iam/pii";

/// Logical paths from architecture section 4.2. The `data` segment is the
/// KV v2 API prefix; policies and docs use these HTTP paths.
pub fn database_creds(workload: &str) -> String {
    format!("database/creds/{workload}")
}

const SEED_ENV: &[&str] = &[
    "PII_KEY",
    "PII_HMAC_KEY",
    "PG_URL",
    "DATABASE_URL",
    "CH_PASSWORD",
    "CLICKHOUSE_PASSWORD",
    "POSTGRES_PASSWORD",
    // A share or MPC token in the environment is scrubbed. Processes read files.
    "MPC_CLIENT_TOKEN",
    "MPC_PEER_TOKEN",
    "MPC_SHARE",
    "MPC_SHARE_HEX",
];

/// Drop secret copies dotenv may have placed in the process environment.
/// Vault is the source after this returns. Non-secret config is left in place.
pub fn scrub_process_env() {
    for name in SEED_ENV {
        std::env::remove_var(name);
    }
}

pub fn secret_read_line(path: &str, result: &str) -> String {
    format!("secret read path={path} result={result}")
}

fn ship_vault(path: &str, result: &str) -> Result<(), Error> {
    crate::assurance::accept_vault_line(&secret_read_line(path, result)).map_err(|_| Error::Audit)
}

/// Remove `user:password@` from any URL in `text`. The user is kept.
pub fn scrub_url(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find("://") {
        out.push_str(&rest[..idx + 3]);
        rest = &rest[idx + 3..];
        let end = rest
            .find(['/', ' ', '\n', '\r', '\t', '"', '\''])
            .unwrap_or(rest.len());
        let userinfo = &rest[..end];
        if let Some(at) = userinfo.rfind('@') {
            let creds = &userinfo[..at];
            let host = &userinfo[at + 1..];
            if let Some(colon) = creds.find(':') {
                out.push_str(&creds[..colon]);
                out.push_str(":<redacted>@");
                out.push_str(host);
            } else {
                out.push_str(userinfo);
            }
        } else {
            out.push_str(userinfo);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workload {
    Backend,
    Signer,
    Coordinator,
    Custodyd,
    Fiatd,
    Staff,
    Init,
    Migrate,
}

impl Workload {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backend => "backend",
            Self::Signer => "signer",
            Self::Coordinator => "coordinator",
            Self::Custodyd => "custodyd",
            Self::Fiatd => "fiatd",
            Self::Staff => "staff",
            Self::Init => "init",
            Self::Migrate => "migrate",
        }
    }

    fn needs_clickhouse(self) -> bool {
        matches!(self, Self::Backend | Self::Init | Self::Migrate)
    }

    fn needs_pii(self) -> bool {
        matches!(self, Self::Backend | Self::Fiatd | Self::Staff)
    }

    fn plan(self, require_pii: bool) -> Vec<PlannedRead> {
        let mut reads = vec![
            PlannedRead {
                path: POSTGRES.to_string(),
                required: true,
            },
            PlannedRead {
                path: database_creds(self.as_str()),
                required: false,
            },
        ];
        if self.needs_clickhouse() {
            reads.push(PlannedRead {
                path: CLICKHOUSE.to_string(),
                required: true,
            });
        }
        if self.needs_pii() {
            reads.push(PlannedRead {
                path: PII.to_string(),
                required: require_pii,
            });
        }
        reads
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn allows(self, path: &str) -> bool {
        self.plan(true).iter().any(|read| read.path == path)
    }
}

struct PlannedRead {
    path: String,
    required: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SecretStr(String);

impl SecretStr {
    fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl fmt::Display for SecretStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("workload {workload} vault login failed ({reason})")]
    Login {
        workload: String,
        reason: &'static str,
    },
    #[error("{message}")]
    Config { message: &'static str },
    #[error("secret read denied for {path}")]
    Denied { path: String },
    #[error("secret missing at {path}")]
    NotFound { path: String },
    #[error("secrets audit failed")]
    Audit,
    #[error("vault token expired")]
    Expired,
    #[error("vault unavailable")]
    Unavailable,
    #[error("secret at {path} is missing {field}")]
    Invalid { path: String, field: &'static str },
}

pub struct Location {
    pub pg_host: String,
    pub pg_port: u16,
    pub ch_host: Option<String>,
    pub ch_port: Option<u16>,
}

impl Location {
    fn from_env(workload: Workload) -> Result<Self, Error> {
        let pg_host = env_required("PG_HOST")?;
        let pg_port = parse_port(&env_required("PG_PORT")?)?;
        let (ch_host, ch_port) = if workload.needs_clickhouse() {
            (
                Some(env_required("CH_HOST")?),
                Some(parse_port(&env_required("CH_PORT")?)?),
            )
        } else {
            (None, None)
        };
        Ok(Self {
            pg_host,
            pg_port,
            ch_host,
            ch_port,
        })
    }
}

fn env_required(name: &'static str) -> Result<String, Error> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(Error::Config {
            message: match name {
                "PG_HOST" => "PG_HOST is not set",
                "PG_PORT" => "PG_PORT is not set",
                "CH_HOST" => "CH_HOST is not set",
                "CH_PORT" => "CH_PORT is not set",
                _ => "secret endpoint is not set",
            },
        }),
    }
}

fn parse_port(value: &str) -> Result<u16, Error> {
    value.trim().parse().map_err(|_| Error::Config {
        message: "database port is not a number",
    })
}

pub struct ClickHouseConn {
    pub url: String,
    pub user: String,
    pub password: SecretStr,
}

impl fmt::Debug for ClickHouseConn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClickHouseConn")
            .field("url", &self.url)
            .field("user", &self.user)
            .field("password", &self.password)
            .finish()
    }
}

pub struct Material {
    pg_user: String,
    pg_password: SecretStr,
    pg_database: String,
    pg_host: String,
    pg_port: u16,
    clickhouse: Option<ClickHouseConn>,
    pii_seal: Option<SecretStr>,
    pii_hmac: Option<SecretStr>,
    kms: Option<Arc<dyn crate::kms::Kms>>,
}

impl fmt::Debug for Material {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Material")
            .field("pg_user", &self.pg_user)
            .field("pg_password", &self.pg_password)
            .field("pg_database", &self.pg_database)
            .field("pg_host", &self.pg_host)
            .field("pg_port", &self.pg_port)
            .field("clickhouse", &self.clickhouse)
            .field("pii", &(self.pii_seal.is_some() && self.pii_hmac.is_some()))
            .field("kms", &self.kms.is_some())
            .finish()
    }
}

impl Material {
    pub fn postgres_url(&self) -> String {
        let user = encode(&self.pg_user);
        let password = encode(self.pg_password.expose());
        format!(
            "postgresql://{user}:{password}@{}:{}/{}",
            self.pg_host, self.pg_port, self.pg_database
        )
    }

    pub fn clickhouse(&self) -> Option<&ClickHouseConn> {
        self.clickhouse.as_ref()
    }

    pub fn pii(&self) -> Option<(&SecretStr, &SecretStr)> {
        Some((self.pii_seal.as_ref()?, self.pii_hmac.as_ref()?))
    }

    pub fn hmac_key(&self) -> Option<&SecretStr> {
        self.pii_hmac.as_ref()
    }

    /// Raw field key kept only so a process with `PII_LEGACY_READ=1` can open
    /// records sealed before envelope encryption. It is not a KEK.
    pub fn legacy_seal_key(&self) -> Option<&SecretStr> {
        self.pii_seal.as_ref()
    }

    pub fn kms(&self) -> Option<Arc<dyn crate::kms::Kms>> {
        self.kms.clone()
    }

    pub(crate) fn set_kms(&mut self, kms: Arc<dyn crate::kms::Kms>) {
        self.kms = Some(kms);
    }
}

fn encode(raw: &str) -> String {
    let mut out = String::new();
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Authenticate this process and read its policy. Fails closed when Vault,
/// the workload identity, or a required path is missing. There is no fallback
/// to `PG_URL` or `PII_KEY`.
pub async fn open(workload: Workload) -> Result<Material, Error> {
    let location = Location::from_env(workload)?;
    let client = Arc::new(VaultClient::connect(workload).await?);
    let mut material =
        assemble(workload, client.as_ref(), &location, crate::venue::is_vn()).await?;
    if crate::venue::is_vn() && workload.needs_pii() {
        let region = std::env::var("KMS_REGION").ok();
        let provider = std::env::var("KMS_PROVIDER").ok();
        crate::kms::require_onshore_kms(region.as_deref(), provider.as_deref())
            .map_err(|message| Error::Config { message })?;
        let hsm = crate::hsm::from_env().map_err(|message| Error::Config { message })?;
        if hsm.label == "fake" {
            log::warn!("hsm boundary is the in-process harness, not a production device");
        }
        log::info!(
            "kms attached keys=pii-field-encryption,totp-seed-encryption hsm={}",
            hsm.label
        );
        material.set_kms(Arc::new(crate::hsm::HsmBoundKms::new(
            transit::TransitKms::new(Arc::clone(&client)),
            hsm.client,
        )));
    }
    client.spawn_renewal();
    log::info!("secrets loaded workload={}", workload.as_str());
    Ok(material)
}

trait SecretRead {
    async fn read(&self, path: &str) -> Result<HashMap<String, String>, Error>;
}

async fn assemble(
    workload: Workload,
    store: &impl SecretRead,
    location: &Location,
    require_pii: bool,
) -> Result<Material, Error> {
    let mut postgres: Option<HashMap<String, String>> = None;
    let mut dynamic: Option<HashMap<String, String>> = None;
    let mut clickhouse: Option<HashMap<String, String>> = None;
    let mut pii: Option<HashMap<String, String>> = None;

    for read in workload.plan(require_pii) {
        match store.read(&read.path).await {
            Ok(fields) => {
                ship_vault(&read.path, "ok")?;
                log::info!("{}", secret_read_line(&read.path, "ok"));
                if read.path == POSTGRES {
                    postgres = Some(fields);
                } else if read.path == CLICKHOUSE {
                    clickhouse = Some(fields);
                } else if read.path == PII {
                    pii = Some(fields);
                } else {
                    dynamic = Some(fields);
                }
            }
            Err(Error::NotFound { .. }) if !read.required => {
                ship_vault(&read.path, "missing")?;
                log::info!("{}", secret_read_line(&read.path, "missing"));
            }
            Err(err) => {
                ship_vault(&read.path, "error")?;
                log::warn!("{}", secret_read_line(&read.path, "error"));
                return Err(err);
            }
        }
    }

    let postgres = postgres.ok_or_else(|| Error::NotFound {
        path: POSTGRES.to_string(),
    })?;
    let mut pg_user = field(&postgres, POSTGRES, "username")?;
    let mut pg_password = field(&postgres, POSTGRES, "password")?;
    let pg_database = field(&postgres, POSTGRES, "database")?;
    if let Some(creds) = dynamic {
        if let Some(user) = creds.get("username").filter(|value| !value.is_empty()) {
            pg_user = user.clone();
        }
        if let Some(password) = creds.get("password").filter(|value| !value.is_empty()) {
            pg_password = password.clone();
        }
    }

    let clickhouse = if workload.needs_clickhouse() {
        let fields = clickhouse.ok_or_else(|| Error::NotFound {
            path: CLICKHOUSE.to_string(),
        })?;
        let database = field(&fields, CLICKHOUSE, "database")?;
        if database != "exchange" {
            return Err(Error::Invalid {
                path: CLICKHOUSE.to_string(),
                field: "database",
            });
        }
        let host = location.ch_host.clone().ok_or(Error::Config {
            message: "CH_HOST is not set",
        })?;
        let port = location.ch_port.ok_or(Error::Config {
            message: "CH_PORT is not set",
        })?;
        Some(ClickHouseConn {
            url: format!("http://{host}:{port}"),
            user: field(&fields, CLICKHOUSE, "username")?,
            password: SecretStr::new(field(&fields, CLICKHOUSE, "password")?),
        })
    } else {
        None
    };

    let (pii_seal, pii_hmac) = if let Some(fields) = pii {
        let hmac = SecretStr::new(field(&fields, PII, "hmac_key")?);
        let seal = match fields.get("seal_key").map(String::as_str) {
            Some(value) if !value.is_empty() => Some(SecretStr::new(value)),
            _ => None,
        };
        (seal, Some(hmac))
    } else {
        (None, None)
    };

    Ok(Material {
        pg_user,
        pg_password: SecretStr::new(pg_password),
        pg_database,
        pg_host: location.pg_host.clone(),
        pg_port: location.pg_port,
        clickhouse,
        pii_seal,
        pii_hmac,
        kms: None,
    })
}

fn field(map: &HashMap<String, String>, path: &str, name: &'static str) -> Result<String, Error> {
    map.get(name)
        .filter(|value| !value.is_empty())
        .cloned()
        .ok_or_else(|| Error::Invalid {
            path: path.to_string(),
            field: name,
        })
}

#[cfg(test)]
mod tests {
    use super::SecretRead;
    use super::*;
    use std::time::Duration;

    fn location() -> Location {
        Location {
            pg_host: "db".to_string(),
            pg_port: 5432,
            ch_host: Some("ch".to_string()),
            ch_port: Some(8123),
        }
    }

    fn postgres_fields(password: &str) -> HashMap<String, String> {
        HashMap::from([
            ("username".to_string(), "app".to_string()),
            ("password".to_string(), password.to_string()),
            ("database".to_string(), "exchange".to_string()),
        ])
    }

    fn clickhouse_fields(password: &str) -> HashMap<String, String> {
        HashMap::from([
            ("username".to_string(), "default".to_string()),
            ("password".to_string(), password.to_string()),
            ("database".to_string(), "exchange".to_string()),
        ])
    }

    fn pii_fields() -> HashMap<String, String> {
        HashMap::from([
            ("seal_key".to_string(), "11".repeat(32)),
            ("hmac_key".to_string(), "22".repeat(32)),
        ])
    }

    fn vault_with_backend(password: &str) -> SimVault {
        let vault = SimVault::new();
        vault.insert(POSTGRES, postgres_fields(password));
        vault.insert(CLICKHOUSE, clickhouse_fields(password));
        vault.insert(PII, pii_fields());
        vault
    }

    #[test]
    fn scrub_url_keeps_the_user_and_drops_the_password() {
        let raw = "connect postgres://app:pink-unicorn-fixture@localhost:5432/exchange failed";
        let scrubbed = scrub_url(raw);
        assert_eq!(
            scrubbed,
            "connect postgres://app:<redacted>@localhost:5432/exchange failed"
        );
        assert!(!scrubbed.contains("pink-unicorn-fixture"));
    }

    #[test]
    fn read_line_names_the_path_and_the_result_only() {
        let line = secret_read_line(POSTGRES, "ok");
        assert_eq!(
            line,
            "secret read path=kv/data/cex/infrastructure/postgres result=ok"
        );
    }

    #[tokio::test]
    async fn backend_boots_with_fake_secrets_and_the_audit_has_no_value() {
        let plaintext = "pink-unicorn-fixture";
        let vault = vault_with_backend(plaintext);
        let session = vault.session(Workload::Backend);
        let material = assemble(Workload::Backend, &session, &location(), true)
            .await
            .unwrap();
        assert!(material.postgres_url().contains(plaintext));
        assert!(material.pii().is_some());
        assert!(material.hmac_key().is_some());
        assert!(material.legacy_seal_key().is_some());
        let rendered = format!("{material:?}{}", vault.audit_text());
        assert!(!rendered.contains(plaintext));
        assert!(!rendered.contains(&"11".repeat(32)));
        assert!(vault.audit_text().contains("result=ok"));
        assert!(vault.audit_text().contains(POSTGRES));
    }

    #[tokio::test]
    async fn hmac_loads_when_the_legacy_seal_key_is_gone() {
        let vault = SimVault::new();
        vault.insert(POSTGRES, postgres_fields("pink-unicorn-fixture"));
        vault.insert(CLICKHOUSE, clickhouse_fields("pink-unicorn-fixture"));
        vault.insert(
            PII,
            HashMap::from([("hmac_key".to_string(), "22".repeat(32))]),
        );
        let material = assemble(
            Workload::Backend,
            &vault.session(Workload::Backend),
            &location(),
            true,
        )
        .await
        .unwrap();
        assert!(material.hmac_key().is_some());
        assert!(material.legacy_seal_key().is_none());
        assert!(material.pii().is_none());
        assert!(material.kms().is_none());
        let rendered = format!("{material:?}");
        assert!(!rendered.contains(&"22".repeat(32)));
    }

    #[tokio::test]
    async fn signer_cannot_read_pii_and_the_denial_is_audited() {
        let plaintext = "pink-unicorn-fixture";
        let vault = vault_with_backend(plaintext);
        let err = vault
            .session(Workload::Signer)
            .read(PII)
            .await
            .expect_err("signer has no pii policy");
        let rendered = format!("{err} {err:?} {}", vault.audit_text());
        assert!(matches!(err, Error::Denied { .. }));
        assert!(rendered.contains("result=deny"));
        assert!(!rendered.contains(plaintext));
        assert!(!rendered.contains(&"11".repeat(32)));
    }

    #[tokio::test]
    async fn audit_failure_does_not_return_the_value() {
        let vault = SimVault::new();
        vault.insert(POSTGRES, postgres_fields("pink-unicorn-fixture"));
        vault.break_audit();
        let err = vault
            .session(Workload::Signer)
            .read(POSTGRES)
            .await
            .expect_err("audit");
        assert_eq!(err, Error::Audit);
        assert!(!err.to_string().contains("pink-unicorn-fixture"));
    }

    #[tokio::test]
    async fn expired_token_fails_closed() {
        let vault = vault_with_backend("pink-unicorn-fixture");
        let session = vault.session_for(Workload::Backend, Duration::ZERO);
        let err = session.read(POSTGRES).await.expect_err("expired");
        assert_eq!(err, Error::Expired);
        assert!(vault.audit_text().contains("result=expired"));
    }

    #[tokio::test]
    async fn dynamic_credential_denial_fails_closed() {
        let vault = vault_with_backend("pink-unicorn-fixture");
        vault.deny_database_creds();
        let session = vault.session(Workload::Backend);
        let err = assemble(Workload::Backend, &session, &location(), true)
            .await
            .expect_err("denied creds");
        assert!(matches!(err, Error::Denied { .. }));
    }

    #[test]
    fn policy_files_match_the_workload_plan() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/vault/policies");
        for workload in [
            Workload::Backend,
            Workload::Signer,
            Workload::Coordinator,
            Workload::Custodyd,
            Workload::Fiatd,
            Workload::Staff,
            Workload::Init,
            Workload::Migrate,
        ] {
            let path = root.join(format!("{}.hcl", workload.as_str()));
            let hcl = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("missing {}", path.display()));
            for read in workload.plan(true) {
                assert!(
                    hcl.contains(&format!("\"{}\"", read.path)),
                    "{} policy missing {}",
                    workload.as_str(),
                    read.path
                );
            }
        }
        let signer = std::fs::read_to_string(root.join("signer.hcl")).unwrap();
        let custodyd = std::fs::read_to_string(root.join("custodyd.hcl")).unwrap();
        assert!(!signer.contains(PII));
        assert!(!custodyd.contains(PII));
        assert!(!signer.contains("database/creds/backend"));
        assert!(signer.contains("database/creds/signer"));
        let coordinator = std::fs::read_to_string(root.join("coordinator.hcl")).unwrap();
        assert!(!coordinator.contains(PII));
        assert!(!coordinator.contains("database/creds/signer"));
        assert!(coordinator.contains("database/creds/coordinator"));
    }
}
