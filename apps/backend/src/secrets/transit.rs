//! Vault Transit adapter. The process may wrap and unwrap a DEK. It cannot
//! export or administer the KEK; those paths are absent from the workload policy.

use std::sync::Arc;

use super::vault::VaultClient;
use super::Error;
use crate::kms::{allowed_key, vault_ciphertext_version, Kms, KmsError, WrappedDek};

pub(crate) struct TransitKms {
    client: Arc<VaultClient>,
}

impl TransitKms {
    pub(crate) fn new(client: Arc<VaultClient>) -> Self {
        Self { client }
    }
}

impl std::fmt::Debug for TransitKms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TransitKms(<redacted>)")
    }
}

impl Kms for TransitKms {
    fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<WrappedDek, KmsError> {
        if !allowed_key(key_id) {
            return Err(KmsError::Rejected);
        }
        let client = Arc::clone(&self.client);
        let key_id = key_id.to_string();
        let name = key_id.clone();
        let dek = *dek;
        let (version, ciphertext) =
            drive(async move { client.transit_encrypt(&name, &dek).await })?;
        Ok(WrappedDek {
            key_id,
            version,
            ciphertext: ciphertext.into_bytes(),
        })
    }

    fn unwrap(&self, wrapped: &WrappedDek) -> Result<[u8; 32], KmsError> {
        if !allowed_key(&wrapped.key_id) || wrapped.version == 0 {
            return Err(KmsError::Rejected);
        }
        let text = std::str::from_utf8(&wrapped.ciphertext).map_err(|_| KmsError::Rejected)?;
        let parsed = vault_ciphertext_version(text).ok_or(KmsError::Rejected)?;
        if parsed != wrapped.version {
            return Err(KmsError::Rejected);
        }
        let client = Arc::clone(&self.client);
        let key_id = wrapped.key_id.clone();
        let ciphertext = text.to_string();
        let dek = drive(async move { client.transit_decrypt(&key_id, &ciphertext).await })?;
        dek.try_into().map_err(|_| KmsError::Rejected)
    }

    fn rotate(&self, key_id: &str) -> Result<u32, KmsError> {
        if !allowed_key(key_id) {
            return Err(KmsError::Rejected);
        }
        let client = Arc::clone(&self.client);
        let key_id = key_id.to_string();
        drive(async move { client.transit_rotate(&key_id).await })
    }
}

fn drive<T: Send>(
    fut: impl std::future::Future<Output = Result<T, Error>> + Send,
) -> Result<T, KmsError> {
    let handle = tokio::runtime::Handle::try_current().map_err(|_| KmsError::Unavailable)?;
    match tokio::task::block_in_place(|| handle.block_on(fut)) {
        Ok(value) => Ok(value),
        Err(Error::Denied { .. }) => Err(KmsError::Denied),
        Err(_) => Err(KmsError::Unavailable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kms::{self, FIELD_KEY_ID};
    use crate::kyc::crypto::PiiKeys;
    use aes_gcm::aead::generic_array::GenericArray;
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::Aes256Gcm;
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::post;
    use axum::{Json, Router};
    use rand::RngCore;
    use std::sync::Mutex;

    struct Fake {
        keks: Mutex<Vec<[u8; 32]>>,
        seen: Mutex<Vec<Vec<u8>>>,
    }

    impl Fake {
        fn new() -> Self {
            let mut kek = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut kek);
            Self {
                keks: Mutex::new(vec![kek]),
                seen: Mutex::new(Vec::new()),
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn transit_wraps_dek_only_and_rotation_keeps_old_records() {
        let fake = Arc::new(Fake::new());
        let app = Router::new()
            .route("/v1/transit/encrypt/{name}", post(encrypt))
            .route("/v1/transit/decrypt/{name}", post(decrypt))
            .route("/v1/transit/keys/{name}/rotate", post(rotate))
            .with_state(Arc::clone(&fake));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        tokio::task::yield_now().await;

        let client = Arc::new(VaultClient::for_test(
            format!("http://{addr}"),
            "test-token".to_string(),
        ));
        let kms = Arc::new(TransitKms::new(Arc::clone(&client)));
        let keys = PiiKeys::with_envelope([9u8; 32], Arc::clone(&kms) as Arc<dyn Kms>, None, false)
            .unwrap();
        let national_id = b"079123456789";
        let first = keys.seal(national_id).unwrap();
        assert_eq!(first[0], kms::ENVELOPE_VERSION);
        assert_eq!(kms::envelope_meta(&first).unwrap().version, 1);
        assert!(!first.windows(12).any(|window| window == national_id));

        let version = Kms::rotate(kms.as_ref(), FIELD_KEY_ID).unwrap();
        assert_eq!(version, 2);
        let second = keys.seal(b"after-rotate").unwrap();
        assert_eq!(kms::envelope_meta(&second).unwrap().version, 2);
        assert_eq!(keys.open(&first).unwrap(), national_id);
        assert_eq!(keys.open(&second).unwrap(), b"after-rotate");

        let seen = fake.seen.lock().expect("seen");
        assert_eq!(seen.len(), 2);
        for dek in seen.iter() {
            assert_eq!(dek.len(), 32);
            assert!(!dek.windows(12).any(|window| window == national_id));
        }
        let rendered = format!("{:?}", TransitKms::new(client));
        assert!(!rendered.contains("test-token"));
        assert!(!rendered.contains("079123456789"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn transit_denial_drops_the_body() {
        let app = Router::new().route("/v1/transit/encrypt/{name}", post(encrypt));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let fake = Arc::new(Fake::new());
        tokio::spawn(async move {
            axum::serve(listener, app.with_state(fake)).await.unwrap();
        });
        tokio::task::yield_now().await;
        let client = Arc::new(VaultClient::for_test(
            format!("http://{addr}"),
            "deny".to_string(),
        ));
        let kms = TransitKms::new(client);
        let err = kms.wrap(FIELD_KEY_ID, &[3u8; 32]).unwrap_err();
        let rendered = format!("{err:?}");
        assert_eq!(err, KmsError::Denied);
        assert!(!rendered.contains("pink-unicorn-fixture"));
    }

    async fn encrypt(
        State(fake): State<Arc<Fake>>,
        Path(name): Path<String>,
        headers: HeaderMap,
        Json(body): Json<serde_json::Value>,
    ) -> axum::response::Response {
        use axum::response::IntoResponse;
        if !kms::allowed_key(&name) {
            return StatusCode::NOT_FOUND.into_response();
        }
        if headers
            .get("x-vault-token")
            .and_then(|value| value.to_str().ok())
            == Some("deny")
        {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"errors": ["pink-unicorn-fixture"]})),
            )
                .into_response();
        }
        let Some(dek) = body
            .get("plaintext")
            .and_then(|value| value.as_str())
            .and_then(kms::b64_decode)
        else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        if dek.len() != 32 {
            return StatusCode::BAD_REQUEST.into_response();
        }
        fake.seen.lock().expect("seen").push(dek.clone());
        let keks = fake.keks.lock().expect("keks");
        let version = keks.len() as u32;
        let kek = keks.last().expect("kek");
        let blob = wrap(kek, dek.as_slice().try_into().expect("32"));
        (
            StatusCode::OK,
            Json(serde_json::json!({
                "data": {
                    "ciphertext": format!("vault:v{version}:{}", kms::b64_encode(&blob)),
                    "key_version": version,
                }
            })),
        )
            .into_response()
    }

    async fn decrypt(
        State(fake): State<Arc<Fake>>,
        Path(name): Path<String>,
        Json(body): Json<serde_json::Value>,
    ) -> axum::response::Response {
        use axum::response::IntoResponse;
        if !kms::allowed_key(&name) {
            return StatusCode::NOT_FOUND.into_response();
        }
        let Some(ciphertext) = body.get("ciphertext").and_then(|value| value.as_str()) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Some(version) = kms::vault_ciphertext_version(ciphertext) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Some(payload) = ciphertext
            .strip_prefix("vault:v")
            .and_then(|rest| rest.split_once(':'))
            .and_then(|(_, encoded)| kms::b64_decode(encoded))
        else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let keks = fake.keks.lock().expect("keks");
        let Some(kek) = keks.get(version as usize - 1) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Ok(dek) = unwrap(kek, &payload) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        (
            StatusCode::OK,
            Json(serde_json::json!({ "data": { "plaintext": kms::b64_encode(&dek) } })),
        )
            .into_response()
    }

    async fn rotate(
        State(fake): State<Arc<Fake>>,
        Path(name): Path<String>,
    ) -> axum::response::Response {
        use axum::response::IntoResponse;
        if !kms::allowed_key(&name) {
            return StatusCode::NOT_FOUND.into_response();
        }
        let mut keks = fake.keks.lock().expect("keks");
        let mut kek = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut kek);
        keks.push(kek);
        (
            StatusCode::OK,
            Json(serde_json::json!({ "data": { "latest_version": keks.len() } })),
        )
            .into_response()
    }

    fn wrap(kek: &[u8; 32], dek: &[u8; 32]) -> Vec<u8> {
        let cipher = Aes256Gcm::new_from_slice(kek).expect("kek");
        let mut nonce = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce);
        let body = cipher
            .encrypt(GenericArray::from_slice(&nonce), dek.as_slice())
            .expect("wrap");
        let mut out = Vec::with_capacity(12 + body.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&body);
        out
    }

    fn unwrap(kek: &[u8; 32], blob: &[u8]) -> Result<[u8; 32], ()> {
        if blob.len() < 12 + 16 {
            return Err(());
        }
        let cipher = Aes256Gcm::new_from_slice(kek).map_err(|_| ())?;
        let plain = cipher
            .decrypt(GenericArray::from_slice(&blob[..12]), &blob[12..])
            .map_err(|_| ())?;
        plain.try_into().map_err(|_| ())
    }
}
