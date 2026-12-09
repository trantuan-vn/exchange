//! In-process harness with the same [`HsmClient`](super::HsmClient) surface as
//! the production adapter. Keys live in the mutex and are zeroed on drop.
//! They are not read from disk and not written back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use aes_gcm::aead::generic_array::GenericArray;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::Aes256Gcm;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

use super::{HsmBlob, HsmClient, HsmError, MAX_SIGN};
use crate::kms::{allowed_key, FIELD_KEY_ID, TOTP_KEY_ID};

const NONCE_LEN: usize = 12;

struct KeyBytes([u8; 32]);

impl Drop for KeyBytes {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

struct Material {
    wrap: KeyBytes,
    sign: KeyBytes,
    version: u32,
}

struct Inner {
    keys: Mutex<HashMap<String, Material>>,
    down: AtomicBool,
}

/// Shared so a test can mark the same harness down after it has been attached.
#[derive(Clone)]
pub(crate) struct FakeHsm {
    inner: Arc<Inner>,
}

impl FakeHsm {
    pub(crate) fn with_dev_keys() -> Self {
        let hsm = Self {
            inner: Arc::new(Inner {
                keys: Mutex::new(HashMap::new()),
                down: AtomicBool::new(false),
            }),
        };
        hsm.install_random(FIELD_KEY_ID);
        hsm.install_random(TOTP_KEY_ID);
        hsm
    }

    #[cfg(test)]
    pub(crate) fn mark_unavailable(&self) {
        self.inner.down.store(true, Ordering::SeqCst);
    }

    fn install_random(&self, key_id: &str) {
        let mut wrap = [0u8; 32];
        let mut sign = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut wrap);
        rand::thread_rng().fill_bytes(&mut sign);
        self.install(key_id, wrap, sign);
        wrap.fill(0);
        sign.fill(0);
    }

    fn install(&self, key_id: &str, mut wrap: [u8; 32], mut sign: [u8; 32]) {
        if allowed_key(key_id) {
            self.inner.keys.lock().expect("hsm").insert(
                key_id.to_string(),
                Material {
                    wrap: KeyBytes(wrap),
                    sign: KeyBytes(sign),
                    version: 1,
                },
            );
        }
        wrap.fill(0);
        sign.fill(0);
    }
}

impl std::fmt::Debug for FakeHsm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let down = self.inner.down.load(Ordering::SeqCst);
        write!(f, "FakeHsm(down={down}, keys=<redacted>)")
    }
}

impl HsmClient for FakeHsm {
    fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<HsmBlob, HsmError> {
        if self.inner.down.load(Ordering::SeqCst) {
            return Err(HsmError::Unavailable);
        }
        if !allowed_key(key_id) {
            return Err(HsmError::Rejected);
        }
        let (mut wrap, version) = {
            let keys = self.inner.keys.lock().expect("hsm");
            let material = keys.get(key_id).ok_or(HsmError::Rejected)?;
            (KeyBytes(material.wrap.0), material.version)
        };
        let ciphertext = aes_wrap(&wrap.0, dek)?;
        wrap.0.fill(0);
        Ok(HsmBlob {
            key_id: key_id.to_string(),
            version,
            ciphertext,
        })
    }

    fn unwrap(&self, blob: &HsmBlob) -> Result<[u8; 32], HsmError> {
        if self.inner.down.load(Ordering::SeqCst) {
            return Err(HsmError::Unavailable);
        }
        if !allowed_key(&blob.key_id) || blob.version == 0 {
            return Err(HsmError::Rejected);
        }
        let mut wrap = {
            let keys = self.inner.keys.lock().expect("hsm");
            let material = keys.get(&blob.key_id).ok_or(HsmError::Rejected)?;
            if material.version != blob.version {
                return Err(HsmError::Rejected);
            }
            KeyBytes(material.wrap.0)
        };
        let dek = aes_unwrap(&wrap.0, &blob.ciphertext)?;
        wrap.0.fill(0);
        Ok(dek)
    }

    fn sign(&self, key_id: &str, message: &[u8]) -> Result<Vec<u8>, HsmError> {
        if self.inner.down.load(Ordering::SeqCst) {
            return Err(HsmError::Unavailable);
        }
        if !allowed_key(key_id) || message.is_empty() || message.len() > MAX_SIGN {
            return Err(HsmError::Rejected);
        }
        let mut sign = {
            let keys = self.inner.keys.lock().expect("hsm");
            let material = keys.get(key_id).ok_or(HsmError::Rejected)?;
            KeyBytes(material.sign.0)
        };
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(&sign.0).map_err(|_| HsmError::Rejected)?;
        mac.update(key_id.as_bytes());
        mac.update(&[0xff]);
        mac.update(message);
        sign.0.fill(0);
        Ok(mac.finalize().into_bytes().to_vec())
    }
}

fn aes_wrap(kek: &[u8; 32], dek: &[u8; 32]) -> Result<Vec<u8>, HsmError> {
    let cipher = Aes256Gcm::new_from_slice(kek).map_err(|_| HsmError::Rejected)?;
    let mut nonce = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce);
    let body = cipher
        .encrypt(GenericArray::from_slice(&nonce), dek.as_slice())
        .map_err(|_| HsmError::Rejected)?;
    let mut out = Vec::with_capacity(1 + NONCE_LEN + body.len());
    out.push(0x01);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    Ok(out)
}

fn aes_unwrap(kek: &[u8; 32], blob: &[u8]) -> Result<[u8; 32], HsmError> {
    if blob.len() < 1 + NONCE_LEN + 16 || blob[0] != 0x01 {
        return Err(HsmError::Rejected);
    }
    let cipher = Aes256Gcm::new_from_slice(kek).map_err(|_| HsmError::Rejected)?;
    let plain = cipher
        .decrypt(
            GenericArray::from_slice(&blob[1..1 + NONCE_LEN]),
            &blob[1 + NONCE_LEN..],
        )
        .map_err(|_| HsmError::Rejected)?;
    plain.try_into().map_err(|_| HsmError::Rejected)
}

#[cfg(test)]
impl FakeHsm {
    pub(crate) fn with_fixed(key_id: &str, wrap: [u8; 32], sign: [u8; 32]) -> Self {
        let hsm = Self {
            inner: Arc::new(Inner {
                keys: Mutex::new(HashMap::new()),
                down: AtomicBool::new(false),
            }),
        };
        hsm.install(key_id, wrap, sign);
        hsm
    }

    pub(crate) fn install_fixed(&self, key_id: &str, wrap: [u8; 32], sign: [u8; 32]) {
        self.install(key_id, wrap, sign);
    }
}
