//! S3-compatible object storage for sealed identity images.
//! The object key contains the account id and the document id, and a create-only
//! PUT refuses a second writer. Bytes never go to PostgreSQL.

use chrono::Utc;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::errors::{ExchangeError, Result};

type HmacSha256 = Hmac<Sha256>;

const EMPTY_PAYLOAD: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

pub struct ObjectStore {
    client: reqwest::Client,
    endpoint: String,
    bucket: String,
    region: String,
    access_key: String,
    secret_key: String,
}

impl ObjectStore {
    pub fn configured() -> bool {
        match std::env::var("KYC_OBJECT_BUCKET") {
            Ok(value) => !value.trim().is_empty(),
            Err(_) => false,
        }
    }

    pub fn from_env() -> Result<Self> {
        let bucket = required("KYC_OBJECT_BUCKET")?;
        let endpoint = required("KYC_OBJECT_ENDPOINT")?;
        let region = required("KYC_OBJECT_REGION")?;
        let access_key = required("KYC_OBJECT_ACCESS_KEY")?;
        let secret_key = required("KYC_OBJECT_SECRET_KEY")?;
        Self::new(endpoint, bucket, region, access_key, secret_key)
    }

    pub fn new(
        endpoint: String,
        bucket: String,
        region: String,
        access_key: String,
        secret_key: String,
    ) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .map_err(|error| ExchangeError::Internal(format!("kyc object client: {error}")))?;
        Ok(Self {
            client,
            endpoint: endpoint.trim_end_matches('/').to_string(),
            bucket,
            region,
            access_key,
            secret_key,
        })
    }

    pub fn key(venue_id: &str, account_id: Uuid, document_id: Uuid) -> String {
        format!("{venue_id}/{account_id}/{document_id}")
    }

    pub async fn put_new(&self, key: &str, bytes: &[u8]) -> Result<()> {
        let response = self.send(reqwest::Method::PUT, key, Some(bytes)).await?;
        let status = response.status();
        if status == reqwest::StatusCode::PRECONDITION_FAILED
            || status == reqwest::StatusCode::CONFLICT
        {
            return Err(ExchangeError::Internal(format!(
                "kyc object already exists: {key}"
            )));
        }
        if !status.is_success() {
            return Err(ExchangeError::Internal(format!(
                "kyc object put {key}: {status}"
            )));
        }
        Ok(())
    }

    pub async fn get(&self, key: &str) -> Result<Vec<u8>> {
        let response = self.send(reqwest::Method::GET, key, None).await?;
        let status = response.status();
        if !status.is_success() {
            return Err(ExchangeError::Internal(format!(
                "kyc object get {key}: {status}"
            )));
        }
        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|error| ExchangeError::Internal(format!("kyc object get {key}: {error}")))
    }

    pub async fn delete(&self, key: &str) -> Result<()> {
        let response = self.send(reqwest::Method::DELETE, key, None).await?;
        let status = response.status();
        if status.is_success() || status == reqwest::StatusCode::NOT_FOUND {
            return Ok(());
        }
        Err(ExchangeError::Internal(format!(
            "kyc object delete {key}: {status}"
        )))
    }

    async fn send(
        &self,
        method: reqwest::Method,
        key: &str,
        body: Option<&[u8]>,
    ) -> Result<reqwest::Response> {
        let url = format!(
            "{}/{}/{}",
            self.endpoint,
            encode_segment(&self.bucket),
            key.split('/')
                .map(encode_segment)
                .collect::<Vec<_>>()
                .join("/")
        );
        let parsed = reqwest::Url::parse(&url)
            .map_err(|error| ExchangeError::Internal(format!("kyc object url: {error}")))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| ExchangeError::Internal("kyc object url has no host".into()))?;
        let host = match parsed.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        };
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let day = now.format("%Y%m%d").to_string();
        let payload = match body {
            Some(bytes) => hex::encode(Sha256::digest(bytes)),
            None => EMPTY_PAYLOAD.to_string(),
        };
        let canonical_uri = parsed.path().to_string();
        let mut headers = vec![
            ("host".to_string(), host.clone()),
            ("x-amz-content-sha256".to_string(), payload.clone()),
            ("x-amz-date".to_string(), amz_date.clone()),
        ];
        if method == reqwest::Method::PUT {
            headers.push(("if-none-match".to_string(), "*".to_string()));
        }
        headers.sort_by(|left, right| left.0.cmp(&right.0));
        let signed_headers = headers
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(";");
        let canonical_headers = headers
            .iter()
            .map(|(name, value)| format!("{name}:{value}\n"))
            .collect::<String>();
        let canonical = format!(
            "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload}"
        );
        let scope = format!("{day}/{}/s3/aws4_request", self.region);
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            hex::encode(Sha256::digest(canonical.as_bytes()))
        );
        let signature = sign(
            &self.secret_key,
            &day,
            &self.region,
            string_to_sign.as_bytes(),
        );
        let authorization = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            self.access_key
        );
        let mut request = self
            .client
            .request(method, parsed)
            .header("authorization", authorization)
            .header("x-amz-content-sha256", payload)
            .header("x-amz-date", amz_date);
        if body.is_some() {
            request = request.header("if-none-match", "*");
        }
        if let Some(bytes) = body {
            request = request.body(bytes.to_vec());
        }
        request
            .send()
            .await
            .map_err(|error| ExchangeError::Internal(format!("kyc object request: {error}")))
    }
}

fn required(name: &'static str) -> Result<String> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value.trim().to_string()),
        _ => Err(ExchangeError::Internal(format!(
            "{name} is required for kyc object storage"
        ))),
    }
}

fn encode_segment(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn sign(secret: &str, day: &str, region: &str, payload: &[u8]) -> String {
    let date_key = hmac(format!("AWS4{secret}").as_bytes(), day.as_bytes());
    let region_key = hmac(&date_key, region.as_bytes());
    let service_key = hmac(&region_key, b"s3");
    let signing_key = hmac(&service_key, b"aws4_request");
    hex::encode(hmac(&signing_key, payload))
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("hmac key");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Bytes;
    use axum::extract::State;
    use axum::http::{HeaderMap, Method, StatusCode, Uri};
    use axum::response::IntoResponse;
    use axum::Router;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    type Objects = Arc<Mutex<HashMap<String, Vec<u8>>>>;

    #[test]
    fn key_contains_account_and_document() {
        let account = Uuid::from_u128(7);
        let document = Uuid::from_u128(9);
        let key = ObjectStore::key("vn", account, document);
        assert_eq!(key, format!("vn/{account}/{document}"));
        assert!(key.contains(&account.to_string()));
        assert!(key.contains(&document.to_string()));
    }

    #[tokio::test]
    async fn second_put_does_not_overwrite() {
        let objects = Arc::new(Mutex::new(HashMap::new()));
        let app = Router::new().fallback(handle).with_state(objects.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let store = ObjectStore::new(
            format!("http://{address}"),
            "kyc-vn".into(),
            "vn".into(),
            "key".into(),
            "secret".into(),
        )
        .unwrap();
        let account = Uuid::from_u128(3);
        let document = Uuid::from_u128(4);
        let key = ObjectStore::key("vn", account, document);
        store.put_new(&key, b"sealed-a").await.unwrap();
        let again = store.put_new(&key, b"sealed-b").await;
        assert!(again.is_err());
        let stored = store.get(&key).await.unwrap();
        assert_eq!(stored, b"sealed-a");
        let path = {
            let guard = objects.lock().expect("objects");
            guard.keys().next().cloned().unwrap_or_default()
        };
        assert!(path.contains(&account.to_string()));
        assert!(path.contains(&document.to_string()));
    }

    async fn handle(
        State(objects): State<Objects>,
        method: Method,
        uri: Uri,
        headers: HeaderMap,
        body: Bytes,
    ) -> impl IntoResponse {
        let path = uri.path().to_string();
        let mut guard = objects.lock().expect("objects");
        match method {
            Method::PUT => {
                if headers
                    .get("if-none-match")
                    .and_then(|value| value.to_str().ok())
                    != Some("*")
                {
                    return (StatusCode::BAD_REQUEST, Vec::new());
                }
                if guard.contains_key(&path) {
                    return (StatusCode::PRECONDITION_FAILED, Vec::new());
                }
                guard.insert(path, body.to_vec());
                (StatusCode::OK, Vec::new())
            }
            Method::GET => match guard.get(&path) {
                Some(bytes) => (StatusCode::OK, bytes.clone()),
                None => (StatusCode::NOT_FOUND, Vec::new()),
            },
            Method::DELETE => {
                guard.remove(&path);
                (StatusCode::NO_CONTENT, Vec::new())
            }
            _ => (StatusCode::METHOD_NOT_ALLOWED, Vec::new()),
        }
    }
}
