//! JSON-RPC over HTTP. Error text names the source and never the URL, which may hold credentials.

use std::sync::OnceLock;
use std::time::Duration;

use serde_json::{json, Value};

use crate::errors::{ExchangeError, Result};

#[derive(Debug, Clone)]
pub enum RpcError {
    /// The node answered with a JSON-RPC error.
    Node { code: i64, message: String },
    /// No usable answer.
    Transport(String),
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Node { code, message } => write!(f, "node error {code}: {message}"),
            Self::Transport(text) => f.write_str(text),
        }
    }
}

impl From<RpcError> for ExchangeError {
    fn from(error: RpcError) -> Self {
        ExchangeError::Internal(error.to_string())
    }
}

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("rpc client")
    })
}

#[derive(Clone)]
pub struct Rpc {
    name: String,
    url: String,
}

impl Rpc {
    pub fn new(name: &str, url: &str) -> Self {
        Self {
            name: name.to_string(),
            url: url.to_string(),
        }
    }

    pub async fn call(&self, method: &str, params: Value) -> std::result::Result<Value, RpcError> {
        let fail = |what: &str| RpcError::Transport(format!("{} {method}: {what}", self.name));
        let response = client()
            .post(&self.url)
            .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
            .send()
            .await
            .map_err(|_| fail("unreachable"))?;
        let status = response.status();
        // Bitcoin Core reports JSON-RPC errors with HTTP 500.
        let mut body: Value = response
            .json()
            .await
            .map_err(|_| fail(&format!("unreadable answer (HTTP {})", status.as_u16())))?;
        if let Some(error) = body.get("error").filter(|error| !error.is_null()) {
            let message: String = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
            return Err(RpcError::Node {
                code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                message: format!("{} {method}: {message}", self.name),
            });
        }
        if !status.is_success() {
            return Err(fail(&format!("HTTP {}", status.as_u16())));
        }
        body.get_mut("result")
            .map(Value::take)
            .ok_or_else(|| fail("answer has no result"))
    }

    pub async fn get(&self, method: &str, params: Value) -> Result<Value> {
        Ok(self.call(method, params).await?)
    }
}

/// Check a URL staff declared.
pub fn check_url(url: &str) -> Result<()> {
    let bad = || ExchangeError::InvalidParameter {
        message: "rpc_url must be an http or https URL".to_string(),
    };
    let parsed = reqwest::Url::parse(url).map_err(|_| bad())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(bad());
    }
    Ok(())
}

/// What staff see of a stored URL: scheme, host and port.
pub fn redact(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(parsed) => {
            let mut shown = parsed.origin().ascii_serialization();
            if parsed.path().len() > 1 || parsed.query().is_some() {
                shown.push_str("/…");
            }
            shown
        }
        Err(_) => "…".to_string(),
    }
}

pub fn malformed(what: &str) -> ExchangeError {
    ExchangeError::Internal(format!("chain answer: {what}"))
}
