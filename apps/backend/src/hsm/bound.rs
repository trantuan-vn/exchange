//! KMS → HSM. The application asks this crypto service. The service approves
//! the key id, then calls the HSM. The inner KMS is reached only after the
//! HSM accepts the operation.

use std::sync::Arc;

use super::{accept_wrap, HsmClient, HsmError, ROTATE_LABEL, UNWRAP_LABEL};
use crate::kms::{allowed_key, Kms, KmsError, WrappedDek};

/// Stored envelopes still come from `inner` (Vault Transit in the venue
/// process). The HSM must wrap the DEK first. That blob is not written to disk.
pub(crate) struct HsmBoundKms<K> {
    inner: K,
    hsm: Arc<dyn HsmClient>,
}

impl<K> HsmBoundKms<K> {
    pub(crate) fn new(inner: K, hsm: Arc<dyn HsmClient>) -> Self {
        Self { inner, hsm }
    }
}

impl<K> std::fmt::Debug for HsmBoundKms<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HsmBoundKms(<redacted>)")
    }
}

impl<K: Kms> Kms for HsmBoundKms<K> {
    fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<WrappedDek, KmsError> {
        if !allowed_key(key_id) {
            return Err(KmsError::Rejected);
        }
        let blob = self.hsm.wrap(key_id, dek).map_err(map_hsm)?;
        accept_wrap(key_id, dek, &blob).map_err(map_hsm)?;
        let mut opened = self.hsm.unwrap(&blob).map_err(map_hsm)?;
        let matches = opened == *dek;
        opened.fill(0);
        if !matches {
            return Err(KmsError::Rejected);
        }
        self.inner.wrap(key_id, dek)
    }

    fn unwrap(&self, wrapped: &WrappedDek) -> Result<[u8; 32], KmsError> {
        if !allowed_key(&wrapped.key_id) {
            return Err(KmsError::Rejected);
        }
        let signature = self
            .hsm
            .sign(&wrapped.key_id, UNWRAP_LABEL)
            .map_err(map_hsm)?;
        if signature.len() < 32 {
            return Err(KmsError::Rejected);
        }
        self.inner.unwrap(wrapped)
    }

    fn rotate(&self, key_id: &str) -> Result<u32, KmsError> {
        if !allowed_key(key_id) {
            return Err(KmsError::Rejected);
        }
        let signature = self.hsm.sign(key_id, ROTATE_LABEL).map_err(map_hsm)?;
        if signature.len() < 32 {
            return Err(KmsError::Rejected);
        }
        self.inner.rotate(key_id)
    }
}

/// Harness KMS whose only wrapping key is the HSM key. Rotation of that key
/// is administrative, so this type refuses it. The venue process keeps
/// Transit as the stored wrap and does not construct this type.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct HsmKms {
    hsm: Arc<dyn HsmClient>,
}

#[cfg_attr(not(test), allow(dead_code))]
impl HsmKms {
    pub(crate) fn new(hsm: Arc<dyn HsmClient>) -> Self {
        Self { hsm }
    }
}

#[cfg_attr(not(test), allow(dead_code))]
impl Kms for HsmKms {
    fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<WrappedDek, KmsError> {
        if !allowed_key(key_id) {
            return Err(KmsError::Rejected);
        }
        let blob = self.hsm.wrap(key_id, dek).map_err(map_hsm)?;
        accept_wrap(key_id, dek, &blob).map_err(map_hsm)?;
        Ok(WrappedDek {
            key_id: blob.key_id,
            version: blob.version,
            ciphertext: blob.ciphertext,
        })
    }

    fn unwrap(&self, wrapped: &WrappedDek) -> Result<[u8; 32], KmsError> {
        if !allowed_key(&wrapped.key_id) {
            return Err(KmsError::Rejected);
        }
        self.hsm
            .unwrap(&super::HsmBlob {
                key_id: wrapped.key_id.clone(),
                version: wrapped.version,
                ciphertext: wrapped.ciphertext.clone(),
            })
            .map_err(map_hsm)
    }

    fn rotate(&self, key_id: &str) -> Result<u32, KmsError> {
        if !allowed_key(key_id) {
            return Err(KmsError::Rejected);
        }
        Err(KmsError::Denied)
    }
}

fn map_hsm(err: HsmError) -> KmsError {
    match err {
        HsmError::Unavailable => KmsError::Unavailable,
        HsmError::Denied => KmsError::Denied,
        HsmError::Rejected => KmsError::Rejected,
    }
}
