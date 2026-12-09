//! PKCS#11 adapter for an onshore device.
//!
//! This build does not load a module and does not open a session. A configured
//! library path is not read. Every cryptographic call fails closed so a missing
//! device cannot fall through to a software token or a key file.

use super::{HsmBlob, HsmClient, HsmError, MAX_SIGN};
use crate::kms::allowed_key;

pub(crate) struct Pkcs11Hsm {
    slot: u64,
}

impl Pkcs11Hsm {
    pub(crate) fn absent(slot: u64) -> Self {
        Self { slot }
    }
}

impl std::fmt::Debug for Pkcs11Hsm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pkcs11Hsm(slot={}, device=absent)", self.slot)
    }
}

impl HsmClient for Pkcs11Hsm {
    fn wrap(&self, key_id: &str, _dek: &[u8; 32]) -> Result<HsmBlob, HsmError> {
        gate(key_id, None)
    }

    fn unwrap(&self, blob: &HsmBlob) -> Result<[u8; 32], HsmError> {
        if !allowed_key(&blob.key_id) || blob.version == 0 || blob.ciphertext.is_empty() {
            return Err(HsmError::Rejected);
        }
        Err(HsmError::Unavailable)
    }

    fn sign(&self, key_id: &str, message: &[u8]) -> Result<Vec<u8>, HsmError> {
        gate(key_id, Some(message))
    }
}

fn gate<T>(key_id: &str, message: Option<&[u8]>) -> Result<T, HsmError> {
    if !allowed_key(key_id) {
        return Err(HsmError::Rejected);
    }
    if let Some(message) = message {
        if message.is_empty() || message.len() > MAX_SIGN {
            return Err(HsmError::Rejected);
        }
    }
    Err(HsmError::Unavailable)
}
