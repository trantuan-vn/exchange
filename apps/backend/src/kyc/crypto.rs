//! The only place that touches AES-GCM or the PII HMAC key.
//!
//! Sealed record: `0x01 || nonce (12 bytes) || ciphertext || tag (16 bytes)`.

use std::sync::OnceLock;

use aes_gcm::aead::generic_array::GenericArray;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::Aes256Gcm;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

use crate::errors::{ExchangeError, Result};

pub const RECORD_VERSION: u8 = 0x01;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

type HmacSha256 = Hmac<Sha256>;

static PROCESS_KEYS: OnceLock<PiiKeys> = OnceLock::new();

/// `PII_KEY` seals records, `PII_HMAC_KEY` keys identity HMACs. Both are 32 bytes.
#[derive(Clone)]
pub struct PiiKeys {
    seal_key: [u8; 32],
    hmac_key: [u8; 32],
}

impl std::fmt::Debug for PiiKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PiiKeys(<redacted>)")
    }
}

impl PiiKeys {
    pub fn new(seal_key: [u8; 32], hmac_key: [u8; 32]) -> Result<Self> {
        if seal_key == hmac_key {
            return Err(ExchangeError::KycDisabled);
        }
        Ok(Self { seal_key, hmac_key })
    }

    /// Missing or malformed keys disable KYC rather than fail open.
    /// Keys installed from Vault take precedence over the environment.
    pub fn from_env() -> Result<Self> {
        if let Some(keys) = PROCESS_KEYS.get() {
            return Ok(keys.clone());
        }
        Self::new(key_from_env("PII_KEY")?, key_from_env("PII_HMAC_KEY")?)
    }

    /// Install keys read from Vault for this process. A second call keeps the first pair.
    pub fn install_process_keys(seal_hex: &str, hmac_hex: &str) -> Result<()> {
        let seal_key = parse_key(seal_hex)?;
        let hmac_key = parse_key(hmac_hex)?;
        if seal_key == hmac_key {
            return Err(ExchangeError::InvalidParameter {
                message: "PII_KEY and PII_HMAC_KEY must differ".to_string(),
            });
        }
        let _ = PROCESS_KEYS.set(Self { seal_key, hmac_key });
        Ok(())
    }

    pub fn seal(&self, plaintext: &[u8]) -> Result<Vec<u8>> {
        let cipher = self.cipher()?;
        let mut nonce = [0u8; NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce);
        let ciphertext = cipher
            .encrypt(GenericArray::from_slice(&nonce), plaintext)
            .map_err(|_| ExchangeError::Internal("seal failed".to_string()))?;
        let mut record = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        record.push(RECORD_VERSION);
        record.extend_from_slice(&nonce);
        record.extend_from_slice(&ciphertext);
        Ok(record)
    }

    pub fn open(&self, record: &[u8]) -> Result<Vec<u8>> {
        if record.len() < 1 + NONCE_LEN + TAG_LEN || record[0] != RECORD_VERSION {
            return Err(ExchangeError::Internal(
                "sealed record malformed".to_string(),
            ));
        }
        let (nonce, ciphertext) = record[1..].split_at(NONCE_LEN);
        self.cipher()?
            .decrypt(GenericArray::from_slice(nonce), ciphertext)
            .map_err(|_| ExchangeError::Internal("sealed record failed authentication".to_string()))
    }

    pub fn open_string(&self, record: &[u8]) -> Result<String> {
        String::from_utf8(self.open(record)?)
            .map_err(|_| ExchangeError::Internal("sealed record is not UTF-8".to_string()))
    }

    /// HMAC-SHA256 over an already-normalized UTF-8 input.
    pub fn hmac(&self, input: &str) -> Vec<u8> {
        let mut mac = <HmacSha256 as Mac>::new_from_slice(&self.hmac_key)
            .expect("HMAC accepts any key length");
        mac.update(input.as_bytes());
        mac.finalize().into_bytes().to_vec()
    }

    pub fn hmac_vn_individual(&self, national_id: &str) -> Vec<u8> {
        self.hmac(&format!(
            "vn_individual:{}",
            normalize_national_id(national_id)
        ))
    }

    pub fn hmac_foreign_individual(&self, nationality: &str, passport: &str) -> Vec<u8> {
        self.hmac(&format!(
            "foreign_individual:{}:{}",
            nationality.trim().to_ascii_uppercase(),
            normalize_passport(passport)
        ))
    }

    pub fn hmac_organization(&self, registration_number: &str) -> Vec<u8> {
        self.hmac(&format!(
            "organization:{}",
            normalize_registration(registration_number)
        ))
    }

    fn cipher(&self) -> Result<Aes256Gcm> {
        <Aes256Gcm as KeyInit>::new_from_slice(&self.seal_key)
            .map_err(|_| ExchangeError::Internal("seal key length".to_string()))
    }
}

/// Seal with `PII_KEY` from the environment.
pub fn seal(plaintext: &[u8]) -> Result<Vec<u8>> {
    PiiKeys::from_env()?.seal(plaintext)
}

/// Open with `PII_KEY` from the environment.
pub fn open(record: &[u8]) -> Result<Vec<u8>> {
    PiiKeys::from_env()?.open(record)
}

fn strip_whitespace(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn normalize_national_id(raw: &str) -> String {
    strip_whitespace(raw)
}

pub fn normalize_passport(raw: &str) -> String {
    strip_whitespace(raw).to_ascii_uppercase()
}

pub fn normalize_registration(raw: &str) -> String {
    strip_whitespace(raw).to_ascii_uppercase()
}

fn key_from_env(name: &str) -> Result<[u8; 32]> {
    let value = std::env::var(name).map_err(|_| ExchangeError::KycDisabled)?;
    parse_key(&value)
}

fn parse_key(value: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(value.trim()).map_err(|_| ExchangeError::KycDisabled)?;
    bytes.try_into().map_err(|_| ExchangeError::KycDisabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> PiiKeys {
        PiiKeys::new([7u8; 32], [9u8; 32]).unwrap()
    }

    #[test]
    fn seal_round_trip_and_format() {
        let keys = keys();
        let record = keys.seal(b"079123456789").unwrap();
        assert_eq!(record[0], RECORD_VERSION);
        assert_eq!(record.len(), 1 + NONCE_LEN + 12 + TAG_LEN);
        assert!(!record.windows(12).any(|w| w == b"079123456789"));
        assert_eq!(keys.open(&record).unwrap(), b"079123456789");
    }

    #[test]
    fn nonce_differs_per_seal() {
        let keys = keys();
        assert_ne!(keys.seal(b"same").unwrap(), keys.seal(b"same").unwrap());
    }

    #[test]
    fn tampered_record_fails() {
        let keys = keys();
        let mut record = keys.seal(b"secret").unwrap();
        let last = record.len() - 1;
        record[last] ^= 1;
        assert!(keys.open(&record).is_err());
        record[0] = 0x02;
        assert!(keys.open(&record).is_err());
    }

    #[test]
    fn identical_keys_rejected() {
        assert!(PiiKeys::new([1u8; 32], [1u8; 32]).is_err());
    }

    #[test]
    fn hmac_inputs_are_normalized() {
        let keys = keys();
        assert_eq!(
            keys.hmac_vn_individual(" 0791 2345 6789 "),
            keys.hmac("vn_individual:079123456789")
        );
        assert_eq!(
            keys.hmac_foreign_individual("us", "x12 3456 7"),
            keys.hmac("foreign_individual:US:X1234567")
        );
        assert_eq!(
            keys.hmac_organization(" 0101 abc "),
            keys.hmac("organization:0101ABC")
        );
        assert_ne!(
            keys.hmac_vn_individual("079123456789"),
            keys.hmac_organization("079123456789")
        );
    }
}
