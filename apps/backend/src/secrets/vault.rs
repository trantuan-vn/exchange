//! HashiCorp Vault HTTP API. Tokens and response bodies are never logged.
//! A non-success status returns an error and drops the body.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{Error, SecretRead, Workload};

struct TokenState {
    token: String,
    renew_at: Instant,
    dead: bool,
}

pub(crate) struct VaultClient {
    http: reqwest::Client,
    addr: String,
    state: Mutex<TokenState>,
}

impl VaultClient {
    pub(crate) async fn connect(workload: Workload) -> Result<Self, Error> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| Error::Unavailable)?;
        let addr = std::env::var("VAULT_ADDR").map_err(|_| Error::Login {
            workload: workload.as_str().to_string(),
            reason: "VAULT_ADDR is not set",
        })?;
        let addr = addr.trim().trim_end_matches('/').to_string();
        if addr.is_empty() {
            return Err(Error::Login {
                workload: workload.as_str().to_string(),
                reason: "VAULT_ADDR is not set",
            });
        }
        let client = Self {
            http,
            addr,
            state: Mutex::new(TokenState {
                token: String::new(),
                renew_at: Instant::now(),
                dead: true,
            }),
        };
        if session_source(&std::env::var("VAULT_AUTH").unwrap_or_default())
            == SessionSource::ProjectedToken
        {
            let path = std::env::var("VAULT_TOKEN_FILE").map_err(|_| Error::Login {
                workload: workload.as_str().to_string(),
                reason: "missing-file",
            })?;
            if path.trim().is_empty() {
                return Err(Error::Login {
                    workload: workload.as_str().to_string(),
                    reason: "missing-file",
                });
            }
            loop {
                if let Some(token) = peek_token_file(&path) {
                    client.install_token(token, 60);
                    if client.lookup_self().await.is_ok() {
                        return Ok(client);
                    }
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
        if let Some(token) = read_token_file("VAULT_TOKEN_FILE", workload)? {
            client.install_token(token, 60);
            client.lookup_self().await?;
            return Ok(client);
        }
        let (role_id, secret_id) = approle_identity(workload)?;
        client.login_approle(workload, &role_id, &secret_id).await?;
        Ok(client)
    }

    pub(crate) fn spawn_renewal(self: &std::sync::Arc<Self>) {
        let client = std::sync::Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let due = {
                    let state = client.state.lock().expect("vault token");
                    state.dead || Instant::now() + Duration::from_secs(120) >= state.renew_at
                };
                if !due {
                    continue;
                }
                if let Err(err) = client.renew().await {
                    log::error!("vault token renew failed: {err}");
                }
            }
        });
    }

    async fn login_approle(
        &self,
        workload: Workload,
        role_id: &str,
        secret_id: &str,
    ) -> Result<(), Error> {
        let body = serde_json::json!({ "role_id": role_id, "secret_id": secret_id });
        let response = self
            .http
            .post(format!("{}/v1/auth/approle/login", self.addr))
            .json(&body)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status();
        if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::BAD_REQUEST {
            return Err(Error::Login {
                workload: workload.as_str().to_string(),
                reason: "rejected",
            });
        }
        if !status.is_success() {
            return Err(Error::Unavailable);
        }
        let bytes = response.bytes().await.map_err(|_| Error::Unavailable)?;
        let (token, ttl) = parse_auth(&bytes).ok_or(Error::Login {
            workload: workload.as_str().to_string(),
            reason: "rejected",
        })?;
        self.install_token(token, ttl);
        Ok(())
    }

    async fn lookup_self(&self) -> Result<(), Error> {
        let token = self.state.lock().expect("vault token").token.clone();
        let response = self
            .http
            .get(format!("{}/v1/auth/token/lookup-self", self.addr))
            .header("X-Vault-Token", &token)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Login {
                workload: "token".to_string(),
                reason: "rejected",
            });
        }
        let bytes = response.bytes().await.map_err(|_| Error::Unavailable)?;
        let ttl = parse_ttl(&bytes).ok_or(Error::Login {
            workload: "token".to_string(),
            reason: "rejected",
        })?;
        self.install_token(token, ttl);
        Ok(())
    }

    async fn renew(&self) -> Result<(), Error> {
        let token = self.state.lock().expect("vault token").token.clone();
        if token.is_empty() {
            return Err(Error::Expired);
        }
        let response = self
            .http
            .post(format!("{}/v1/auth/token/renew-self", self.addr))
            .header("X-Vault-Token", &token)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        if !response.status().is_success() {
            self.state.lock().expect("vault token").dead = true;
            return Err(Error::Expired);
        }
        let bytes = response.bytes().await.map_err(|_| Error::Unavailable)?;
        if let Some((next, ttl)) = parse_auth(&bytes) {
            self.install_token(next, ttl);
        } else if let Some(ttl) = parse_ttl(&bytes) {
            self.install_token(token, ttl);
        } else {
            self.state.lock().expect("vault token").dead = true;
            return Err(Error::Expired);
        }
        Ok(())
    }

    fn install_token(&self, token: String, ttl_secs: u64) {
        let half = (ttl_secs / 2).max(1);
        let mut state = self.state.lock().expect("vault token");
        state.token = token;
        state.renew_at = Instant::now() + Duration::from_secs(half);
        state.dead = false;
    }

    async fn ensure_token(&self) -> Result<String, Error> {
        let (token, renew_at, dead) = {
            let state = self.state.lock().expect("vault token");
            (state.token.clone(), state.renew_at, state.dead)
        };
        if dead || token.is_empty() {
            return Err(Error::Expired);
        }
        if Instant::now() + Duration::from_secs(30) >= renew_at {
            self.renew().await?;
            return Ok(self.state.lock().expect("vault token").token.clone());
        }
        Ok(token)
    }

    #[cfg(test)]
    pub(crate) fn for_test(addr: String, token: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            addr,
            state: Mutex::new(TokenState {
                token,
                renew_at: Instant::now() + Duration::from_secs(3600),
                dead: false,
            }),
        }
    }

    pub(crate) async fn transit_encrypt(
        &self,
        key_id: &str,
        dek: &[u8; 32],
    ) -> Result<(u32, String), Error> {
        self.transit_key(key_id)?;
        let token = self.ensure_token().await?;
        let response = self
            .http
            .post(format!("{}/v1/transit/encrypt/{key_id}", self.addr))
            .header("X-Vault-Token", &token)
            .json(&serde_json::json!({
                "plaintext": crate::kms::b64_encode(dek),
            }))
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        self.transit_body(
            response,
            &format!("transit/encrypt/{key_id}"),
            parse_transit_encrypt,
        )
        .await
    }

    pub(crate) async fn transit_decrypt(
        &self,
        key_id: &str,
        ciphertext: &str,
    ) -> Result<Vec<u8>, Error> {
        self.transit_key(key_id)?;
        let token = self.ensure_token().await?;
        let response = self
            .http
            .post(format!("{}/v1/transit/decrypt/{key_id}", self.addr))
            .header("X-Vault-Token", &token)
            .json(&serde_json::json!({ "ciphertext": ciphertext }))
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        self.transit_body(
            response,
            &format!("transit/decrypt/{key_id}"),
            parse_transit_decrypt,
        )
        .await
    }

    pub(crate) async fn transit_rotate(&self, key_id: &str) -> Result<u32, Error> {
        self.transit_key(key_id)?;
        let token = self.ensure_token().await?;
        let response = self
            .http
            .post(format!("{}/v1/transit/keys/{key_id}/rotate", self.addr))
            .header("X-Vault-Token", &token)
            .json(&serde_json::json!({}))
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        self.transit_body(
            response,
            &format!("transit/keys/{key_id}/rotate"),
            parse_transit_rotate,
        )
        .await
    }

    fn transit_key(&self, key_id: &str) -> Result<(), Error> {
        if crate::kms::allowed_key(key_id) {
            Ok(())
        } else {
            Err(Error::Denied {
                path: "transit".to_string(),
            })
        }
    }

    async fn transit_body<T>(
        &self,
        response: reqwest::Response,
        path: &str,
        parse: fn(&[u8]) -> Option<T>,
    ) -> Result<T, Error> {
        let status = response.status();
        if status == reqwest::StatusCode::FORBIDDEN {
            let _ = response.bytes().await;
            return Err(Error::Denied {
                path: path.to_string(),
            });
        }
        if !status.is_success() {
            let _ = response.bytes().await;
            return Err(Error::Unavailable);
        }
        let bytes = response.bytes().await.map_err(|_| Error::Unavailable)?;
        parse(&bytes).ok_or(Error::Unavailable)
    }
}

impl SecretRead for VaultClient {
    async fn read(&self, path: &str) -> Result<HashMap<String, String>, Error> {
        let token = self.ensure_token().await?;
        let response = self
            .http
            .get(format!("{}/v1/{path}", self.addr))
            .header("X-Vault-Token", token)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        let status = response.status();
        if status == reqwest::StatusCode::FORBIDDEN {
            // Drop the body; never surface Vault error text to the caller.
            let _ = response.bytes().await;
            return Err(Error::Denied {
                path: path.to_string(),
            });
        }
        if status == reqwest::StatusCode::NOT_FOUND
            || (status == reqwest::StatusCode::BAD_REQUEST && path.starts_with("database/creds/"))
        {
            // Database engine returns 400 "unknown role" when the role is not
            // configured. Treat that like a missing optional overlay.
            let _ = response.bytes().await;
            return Err(Error::NotFound {
                path: path.to_string(),
            });
        }
        if !status.is_success() {
            // Audit-device failure and other Vault errors must not yield a body.
            let _ = response.bytes().await;
            return Err(Error::Unavailable);
        }
        let bytes = response.bytes().await.map_err(|_| Error::Unavailable)?;
        parse_secret(&bytes).ok_or(Error::Unavailable)
    }
}

impl std::fmt::Debug for VaultClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultClient")
            .field("addr", &self.addr)
            .finish_non_exhaustive()
    }
}

/// Kubernetes auth reads a token another controller already issued for the
/// ServiceAccount. This process does not call the Vault login API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionSource {
    ProjectedToken,
    Login,
}

pub fn session_source(mode: &str) -> SessionSource {
    if mode.eq_ignore_ascii_case("kubernetes") {
        SessionSource::ProjectedToken
    } else {
        SessionSource::Login
    }
}

/// Renew an existing shared token. Log in only when that token is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedTokenAction {
    Renew,
    Login,
}

pub fn shared_token_action(has_live_token: bool) -> SharedTokenAction {
    if has_live_token {
        SharedTokenAction::Renew
    } else {
        SharedTokenAction::Login
    }
}

fn peek_token_file(path: &str) -> Option<String> {
    let token = std::fs::read_to_string(path).ok()?;
    let token = token.trim().to_string();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

fn read_token_file(name: &str, workload: Workload) -> Result<Option<String>, Error> {
    let Ok(path) = std::env::var(name) else {
        return Ok(None);
    };
    if path.trim().is_empty() {
        return Ok(None);
    }
    let token = std::fs::read_to_string(&path).map_err(|_| Error::Login {
        workload: workload.as_str().to_string(),
        reason: "missing-file",
    })?;
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err(Error::Login {
            workload: workload.as_str().to_string(),
            reason: "missing-file",
        });
    }
    Ok(Some(token))
}

fn approle_identity(workload: Workload) -> Result<(String, String), Error> {
    let dir = std::env::var("VAULT_TOKEN_DIR").unwrap_or_else(|_| "data/vault/tokens".to_string());
    let name = workload.as_str();
    let role = read_identity(
        &PathBuf::from(&dir).join(format!("{name}.role_id")),
        workload,
    )?;
    let secret = read_identity(
        &PathBuf::from(&dir).join(format!("{name}.secret_id")),
        workload,
    )?;
    Ok((role, secret))
}

fn read_identity(path: &std::path::Path, workload: Workload) -> Result<String, Error> {
    let value = std::fs::read_to_string(path).map_err(|_| Error::Login {
        workload: workload.as_str().to_string(),
        reason: "missing-file",
    })?;
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err(Error::Login {
            workload: workload.as_str().to_string(),
            reason: "missing-file",
        });
    }
    Ok(value)
}

fn parse_auth(bytes: &[u8]) -> Option<(String, u64)> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let auth = value.get("auth")?;
    let token = auth.get("client_token")?.as_str()?.trim().to_string();
    if token.is_empty() {
        return None;
    }
    let ttl = auth
        .get("lease_duration")
        .and_then(|ttl| ttl.as_u64())
        .unwrap_or(3600);
    Some((token, ttl.max(1)))
}

fn parse_ttl(bytes: &[u8]) -> Option<u64> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    value
        .pointer("/data/ttl")
        .and_then(|ttl| ttl.as_u64())
        .or_else(|| {
            value
                .pointer("/data/lease_duration")
                .and_then(|ttl| ttl.as_u64())
        })
}

fn parse_transit_encrypt(bytes: &[u8]) -> Option<(u32, String)> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let data = value.get("data")?;
    let ciphertext = data.get("ciphertext")?.as_str()?.to_string();
    let version = u32::try_from(data.get("key_version")?.as_u64()?).ok()?;
    if version == 0 || ciphertext.len() > 4096 {
        return None;
    }
    if crate::kms::vault_ciphertext_version(&ciphertext)? != version {
        return None;
    }
    Some((version, ciphertext))
}

fn parse_transit_decrypt(bytes: &[u8]) -> Option<Vec<u8>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let text = value.pointer("/data/plaintext")?.as_str()?;
    let dek = crate::kms::b64_decode(text)?;
    if dek.len() == 32 {
        Some(dek)
    } else {
        None
    }
}

fn parse_transit_rotate(bytes: &[u8]) -> Option<u32> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let version = u32::try_from(value.pointer("/data/latest_version")?.as_u64()?).ok()?;
    if version == 0 {
        None
    } else {
        Some(version)
    }
}

fn parse_secret(bytes: &[u8]) -> Option<HashMap<String, String>> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let data = value.get("data")?;
    let fields = data.get("data").unwrap_or(data);
    let object = fields.as_object()?;
    let mut out = HashMap::new();
    for (key, item) in object {
        if let Some(text) = item.as_str() {
            out.insert(key.clone(), text.to_string());
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::SecretRead;
    use super::*;

    #[test]
    fn transit_ciphertext_must_carry_the_same_version() {
        let ok = br#"{"data":{"ciphertext":"vault:v2:YQ==","key_version":2}}"#;
        assert_eq!(
            parse_transit_encrypt(ok)
                .as_ref()
                .map(|(version, text)| (*version, text.as_str())),
            Some((2, "vault:v2:YQ=="))
        );
        let mismatch = br#"{"data":{"ciphertext":"vault:v1:YQ==","key_version":2}}"#;
        assert!(parse_transit_encrypt(mismatch).is_none());
        let encoded = crate::kms::b64_encode(&[1u8; 32]);
        let body = format!(r#"{{"data":{{"plaintext":"{encoded}"}}}}"#);
        assert_eq!(
            parse_transit_decrypt(body.as_bytes()).unwrap(),
            vec![1u8; 32]
        );
        assert_eq!(
            parse_transit_rotate(br#"{"data":{"latest_version":3}}"#),
            Some(3)
        );
    }

    #[test]
    fn parses_kv_v2_without_keeping_unknown_shapes() {
        let body = br#"{"data":{"data":{"username":"app","password":"pink-unicorn-fixture"},"metadata":{"version":1}}}"#;
        let fields = parse_secret(body).unwrap();
        assert_eq!(fields.get("username").map(String::as_str), Some("app"));
        assert_eq!(
            fields.get("password").map(String::as_str),
            Some("pink-unicorn-fixture")
        );
    }

    #[test]
    fn parses_database_creds_shape() {
        let body = br#"{"data":{"username":"v-backend","password":"pink-unicorn-fixture"}}"#;
        let fields = parse_secret(body).unwrap();
        assert_eq!(
            fields.get("username").map(String::as_str),
            Some("v-backend")
        );
    }

    #[test]
    fn debug_of_the_client_does_not_include_the_token() {
        let client = VaultClient {
            http: reqwest::Client::new(),
            addr: "http://127.0.0.1:8200".to_string(),
            state: Mutex::new(TokenState {
                token: "hvs.unit-test-token".to_string(),
                renew_at: Instant::now(),
                dead: false,
            }),
        };
        let rendered = format!("{client:?}");
        assert!(!rendered.contains("hvs.unit-test-token"));
        assert!(!rendered.contains("unit-test-token"));
    }

    #[tokio::test]
    async fn forbidden_read_returns_denied_and_drops_the_body() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0_u8; 2048];
            let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut buf).await;
            let body = b"{\"data\":{\"data\":{\"password\":\"pink-unicorn-fixture\"}}}";
            let header = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
            let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, body).await;
        });
        let client = VaultClient {
            http: reqwest::Client::new(),
            addr: format!("http://{addr}"),
            state: Mutex::new(TokenState {
                token: "hvs.unit-test-token".to_string(),
                renew_at: Instant::now() + Duration::from_secs(3600),
                dead: false,
            }),
        };
        let err = SecretRead::read(&client, "kv/data/cex/infrastructure/postgres")
            .await
            .expect_err("denied");
        let rendered = format!("{err} {err:?} {client:?}");
        assert!(matches!(err, Error::Denied { .. }));
        assert!(!rendered.contains("pink-unicorn-fixture"));
        assert!(!rendered.contains("hvs.unit-test-token"));
    }

    #[tokio::test]
    async fn unknown_database_role_is_treated_as_missing() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0_u8; 2048];
            let _ = tokio::io::AsyncReadExt::read(&mut socket, &mut buf).await;
            let body = b"{\"errors\":[\"unknown role: backend\"]}";
            let header = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, header.as_bytes()).await;
            let _ = tokio::io::AsyncWriteExt::write_all(&mut socket, body).await;
        });
        let client = VaultClient {
            http: reqwest::Client::new(),
            addr: format!("http://{addr}"),
            state: Mutex::new(TokenState {
                token: "hvs.unit-test-token".to_string(),
                renew_at: Instant::now() + Duration::from_secs(3600),
                dead: false,
            }),
        };
        let err = SecretRead::read(&client, "database/creds/backend")
            .await
            .expect_err("missing role");
        assert!(matches!(err, Error::NotFound { .. }));
        let rendered = format!("{err} {err:?}");
        assert!(!rendered.contains("unknown role"));
    }

    #[test]
    fn kubernetes_auth_does_not_login_from_this_process() {
        assert_eq!(session_source("kubernetes"), SessionSource::ProjectedToken);
        assert_eq!(session_source("Kubernetes"), SessionSource::ProjectedToken);
        assert_eq!(session_source(""), SessionSource::Login);
        assert_eq!(session_source("approle"), SessionSource::Login);
        assert_eq!(shared_token_action(true), SharedTokenAction::Renew);
        assert_eq!(shared_token_action(false), SharedTokenAction::Login);
    }
}
