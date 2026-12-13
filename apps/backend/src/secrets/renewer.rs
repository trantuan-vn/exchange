//! One process logs into Vault with the backend ServiceAccount and renews that
//! token. New pods mount the secret. They do not call the login API.

use std::time::Duration;

use base64::Engine;
use serde_json::Value;

use super::vault::{shared_token_action, SharedTokenAction};

const LOGIN_PATH: &str = "/v1/auth/kubernetes/login";
const RENEW_PATH: &str = "/v1/auth/token/renew-self";

pub async fn run() -> Result<(), String> {
    let http = kube_client()?;
    let vault = vault_addr()?;
    let role = std::env::var("VAULT_K8S_ROLE").unwrap_or_else(|_| "exchange-backend".to_string());
    let secret =
        std::env::var("VAULT_TOKEN_SECRET").unwrap_or_else(|_| "backend-vault-token".to_string());
    let namespace = namespace();
    loop {
        if let Err(error) = tick(&http, &vault, &role, &namespace, &secret).await {
            log::error!("vault token renewer: {error}");
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

async fn tick(
    http: &reqwest::Client,
    vault: &str,
    role: &str,
    namespace: &str,
    secret: &str,
) -> Result<(), String> {
    let sa = std::fs::read_to_string("/var/run/secrets/kubernetes.io/serviceaccount/token")
        .map_err(|_| "service account token is missing".to_string())?;
    let sa = sa.trim().to_string();
    if sa.is_empty() {
        return Err("service account token is missing".into());
    }
    let existing = read_secret_token(http, &sa, namespace, secret).await?;
    let action = shared_token_action(existing.is_some());
    let token = match (action, existing) {
        (SharedTokenAction::Renew, Some(current)) => {
            if renew(http, vault, &current).await.is_ok() {
                current
            } else {
                login(http, vault, role, &sa).await?
            }
        }
        _ => login(http, vault, role, &sa).await?,
    };
    write_secret_token(http, &sa, namespace, secret, &token).await
}

fn vault_addr() -> Result<String, String> {
    let addr = std::env::var("VAULT_ADDR").map_err(|_| "VAULT_ADDR is not set".to_string())?;
    let addr = addr.trim().trim_end_matches('/').to_string();
    if addr.is_empty() {
        return Err("VAULT_ADDR is not set".into());
    }
    Ok(addr)
}

fn namespace() -> String {
    std::env::var("POD_NAMESPACE").unwrap_or_else(|_| {
        std::fs::read_to_string("/var/run/secrets/kubernetes.io/serviceaccount/namespace")
            .unwrap_or_else(|_| "exchange-vn".into())
            .trim()
            .to_string()
    })
}

fn kube_client() -> Result<reqwest::Client, String> {
    let pem = std::fs::read("/var/run/secrets/kubernetes.io/serviceaccount/ca.crt")
        .map_err(|_| "kubernetes ca is missing".to_string())?;
    let cert = reqwest::Certificate::from_pem(&pem)
        .map_err(|_| "kubernetes ca is not a pem".to_string())?;
    let sa = std::fs::read_to_string("/var/run/secrets/kubernetes.io/serviceaccount/token")
        .map_err(|_| "service account token is missing".to_string())?;
    if sa.trim().is_empty() {
        return Err("service account token is missing".into());
    }
    reqwest::Client::builder()
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "kubernetes client".to_string())
}

fn kube_base() -> Result<String, String> {
    let host = std::env::var("KUBERNETES_SERVICE_HOST")
        .map_err(|_| "KUBERNETES_SERVICE_HOST is not set".to_string())?;
    let port = std::env::var("KUBERNETES_SERVICE_PORT").unwrap_or_else(|_| "443".to_string());
    Ok(format!("https://{host}:{port}"))
}

async fn read_secret_token(
    http: &reqwest::Client,
    sa: &str,
    namespace: &str,
    name: &str,
) -> Result<Option<String>, String> {
    let url = format!(
        "{}/api/v1/namespaces/{namespace}/secrets/{name}",
        kube_base()?
    );
    let response = http
        .get(url)
        .bearer_auth(sa)
        .send()
        .await
        .map_err(|_| "kubernetes secret read failed".to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err("kubernetes secret read failed".into());
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| "kubernetes secret read failed".to_string())?;
    let Some(encoded) = body
        .get("data")
        .and_then(|data| data.get("token"))
        .and_then(Value::as_str)
    else {
        return Ok(None);
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| "kubernetes secret token is not base64".to_string())?;
    let token =
        String::from_utf8(bytes).map_err(|_| "kubernetes secret token is not utf-8".to_string())?;
    let token = token.trim().to_string();
    if token.is_empty() {
        Ok(None)
    } else {
        Ok(Some(token))
    }
}

async fn write_secret_token(
    http: &reqwest::Client,
    sa: &str,
    namespace: &str,
    name: &str,
    token: &str,
) -> Result<(), String> {
    let url = format!(
        "{}/api/v1/namespaces/{namespace}/secrets/{name}",
        kube_base()?
    );
    let patch = serde_json::json!({ "stringData": { "token": token } });
    let response = http
        .patch(&url)
        .bearer_auth(sa)
        .header("content-type", "application/merge-patch+json")
        .json(&patch)
        .send()
        .await
        .map_err(|_| "kubernetes secret write failed".to_string())?;
    if response.status().is_success() {
        return Ok(());
    }
    if response.status() != reqwest::StatusCode::NOT_FOUND {
        return Err("kubernetes secret write failed".into());
    }
    let create = serde_json::json!({
        "apiVersion": "v1",
        "kind": "Secret",
        "metadata": { "name": name },
        "stringData": { "token": token }
    });
    let response = http
        .post(format!(
            "{}/api/v1/namespaces/{namespace}/secrets",
            kube_base()?
        ))
        .bearer_auth(sa)
        .json(&create)
        .send()
        .await
        .map_err(|_| "kubernetes secret write failed".to_string())?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err("kubernetes secret write failed".into())
    }
}

async fn renew(http: &reqwest::Client, vault: &str, token: &str) -> Result<(), String> {
    let response = http
        .post(format!("{vault}{RENEW_PATH}"))
        .header("X-Vault-Token", token)
        .json(&serde_json::json!({}))
        .send()
        .await
        .map_err(|_| "vault renew failed".to_string())?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err("vault renew failed".into())
    }
}

async fn login(
    http: &reqwest::Client,
    vault: &str,
    role: &str,
    jwt: &str,
) -> Result<String, String> {
    let response = http
        .post(format!("{vault}{LOGIN_PATH}"))
        .json(&serde_json::json!({ "role": role, "jwt": jwt }))
        .send()
        .await
        .map_err(|_| "vault kubernetes login failed".to_string())?;
    if !response.status().is_success() {
        return Err("vault kubernetes login failed".into());
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| "vault kubernetes login failed".to_string())?;
    let token = body
        .get("auth")
        .and_then(|auth| auth.get("client_token"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if token.is_empty() {
        return Err("vault kubernetes login failed".into());
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_is_the_kubernetes_auth_path() {
        assert_eq!(LOGIN_PATH, "/v1/auth/kubernetes/login");
        assert_eq!(RENEW_PATH, "/v1/auth/token/renew-self");
    }
}
