//! The only place that touches AES-GCM or the PII HMAC key.
//!
//! Legacy record (`0x01`): `nonce || ciphertext || tag`, sealed with the raw
//! field key. Readable only while the migration window is open.
//! Envelope record (`0x02`): DEK wrapped by the KMS, plus `key_id` and version.
//! New writes use the envelope once a KMS is installed. The KEK is not here.

use std::sync::{Arc, OnceLock};

use aes_gcm::aead::generic_array::GenericArray;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::Aes256Gcm;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;

use crate::errors::{ExchangeError, Result};
use crate::kms::{self, Kms};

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
    kms: Option<Arc<dyn Kms>>,
    /// When a KMS is installed, `0x01` records open only if this is set.
    legacy_read: bool,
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
        Ok(Self {
            seal_key,
            hmac_key,
            kms: None,
            legacy_read: true,
        })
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
        let _ = PROCESS_KEYS.set(Self {
            seal_key,
            hmac_key,
            kms: None,
            legacy_read: true,
        });
        Ok(())
    }

    /// Install the Vault Transit KMS for this process. `legacy_seal_hex` is
    /// the raw field key, and only while `PII_LEGACY_READ=1`.
    pub fn install_envelope(
        hmac_hex: &str,
        legacy_seal_hex: Option<&str>,
        kms: Arc<dyn Kms>,
        legacy_read: bool,
    ) -> Result<()> {
        let keys = Self::with_hex(hmac_hex, legacy_seal_hex, kms, legacy_read)?;
        let _ = PROCESS_KEYS.set(keys);
        Ok(())
    }

    pub fn with_envelope(
        hmac_key: [u8; 32],
        kms: Arc<dyn Kms>,
        legacy_seal: Option<[u8; 32]>,
        legacy_read: bool,
    ) -> Result<Self> {
        if let Some(seal) = legacy_seal {
            if seal == hmac_key {
                return Err(ExchangeError::InvalidParameter {
                    message: "PII_KEY and PII_HMAC_KEY must differ".to_string(),
                });
            }
        } else if legacy_read {
            return Err(ExchangeError::KycDisabled);
        }
        Ok(Self {
            seal_key: legacy_seal.unwrap_or([0u8; 32]),
            hmac_key,
            kms: Some(kms),
            legacy_read,
        })
    }

    fn with_hex(
        hmac_hex: &str,
        legacy_seal_hex: Option<&str>,
        kms: Arc<dyn Kms>,
        legacy_read: bool,
    ) -> Result<Self> {
        let hmac_key = parse_key(hmac_hex)?;
        let legacy_seal = match legacy_seal_hex {
            Some(hex) => Some(parse_key(hex)?),
            None => None,
        };
        Self::with_envelope(hmac_key, kms, legacy_seal, legacy_read)
    }

    /// Wire the keys `secrets::open` just loaded. No-op off the Vietnam venue.
    pub fn install_from_material(material: &crate::secrets::Material) -> Result<()> {
        if !crate::venue::is_vn() {
            return Ok(());
        }
        let hmac = material
            .hmac_key()
            .ok_or_else(|| ExchangeError::InvalidParameter {
                message: "VENUE_ID=vn needs hmac_key in Vault".to_string(),
            })?;
        let legacy_read = legacy_read_enabled();
        let legacy = if legacy_read {
            Some(
                material
                    .legacy_seal_key()
                    .ok_or_else(|| ExchangeError::InvalidParameter {
                        message: "PII_LEGACY_READ=1 needs seal_key in Vault".to_string(),
                    })?
                    .expose(),
            )
        } else {
            None
        };
        let kms = material
            .kms()
            .ok_or_else(|| ExchangeError::InvalidParameter {
                message: "VENUE_ID=vn needs an onshore kms".to_string(),
            })?;
        Self::install_envelope(hmac.expose(), legacy, kms, legacy_read)?;
        log::info!(
            "pii envelope legacy_read={}",
            if legacy_read { "on" } else { "off" }
        );
        Ok(())
    }

    pub fn has_kms(&self) -> bool {
        self.kms.is_some()
    }

    pub fn seal_with_key(key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>> {
        let cipher = <Aes256Gcm as KeyInit>::new_from_slice(key)
            .map_err(|_| ExchangeError::Internal("seal key length".to_string()))?;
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

    pub fn open_with_key(key: &[u8; 32], record: &[u8]) -> Result<Vec<u8>> {
        if record.len() < 1 + NONCE_LEN + TAG_LEN || record.first() != Some(&RECORD_VERSION) {
            return Err(ExchangeError::Internal(
                "sealed record malformed".to_string(),
            ));
        }
        let cipher = <Aes256Gcm as KeyInit>::new_from_slice(key)
            .map_err(|_| ExchangeError::Internal("seal key length".to_string()))?;
        let (nonce, ciphertext) = record[1..].split_at(NONCE_LEN);
        cipher
            .decrypt(GenericArray::from_slice(nonce), ciphertext)
            .map_err(|_| ExchangeError::Internal("sealed record failed authentication".to_string()))
    }

    pub fn seal(&self, plaintext: &[u8]) -> Result<Vec<u8>> {
        if let Some(kms) = &self.kms {
            return kms::seal(kms.as_ref(), kms::FIELD_KEY_ID, plaintext).map_err(kms_error);
        }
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

    /// TOTP seeds use their own KEK. There is no fallback onto the field key.
    pub fn seal_totp(&self, seed: &[u8]) -> Result<Vec<u8>> {
        let kms = self
            .kms
            .as_ref()
            .ok_or_else(|| ExchangeError::Internal("kms unavailable".to_string()))?;
        kms::seal(kms.as_ref(), kms::TOTP_KEY_ID, seed).map_err(kms_error)
    }

    pub fn open(&self, record: &[u8]) -> Result<Vec<u8>> {
        if record.first() == Some(&kms::ENVELOPE_VERSION) {
            let kms = self
                .kms
                .as_ref()
                .ok_or_else(|| ExchangeError::Internal("kms unavailable".to_string()))?;
            return kms::open(kms.as_ref(), record).map_err(kms_error);
        }
        if record.first() == Some(&RECORD_VERSION) {
            if self.kms.is_some() && !self.legacy_read {
                return Err(ExchangeError::Internal("legacy seal disabled".to_string()));
            }
            return self.open_v1(record);
        }
        Err(ExchangeError::Internal(
            "sealed record malformed".to_string(),
        ))
    }

    fn open_v1(&self, record: &[u8]) -> Result<Vec<u8>> {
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

fn legacy_read_enabled() -> bool {
    legacy_read_flag(std::env::var("PII_LEGACY_READ").ok().as_deref())
}

fn legacy_read_flag(value: Option<&str>) -> bool {
    matches!(value.map(str::trim), Some("1"))
}

fn kms_error(error: kms::KmsError) -> ExchangeError {
    let message = match error {
        kms::KmsError::Denied => "kms denied",
        kms::KmsError::Rejected => "kms rejected",
        kms::KmsError::Unavailable => "kms unavailable",
    };
    ExchangeError::Internal(message.to_string())
}

fn parse_key(value: &str) -> Result<[u8; 32]> {
    let bytes = hex::decode(value.trim()).map_err(|_| ExchangeError::KycDisabled)?;
    bytes.try_into().map_err(|_| ExchangeError::KycDisabled)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::kms::Kms;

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

    #[test]
    fn envelope_rotation_and_legacy_window() {
        let kms = Arc::new(local_kms());
        let legacy = PiiKeys::new([7u8; 32], [9u8; 32]).unwrap();
        let old = legacy.seal(b"079123456789").unwrap();
        assert_eq!(old[0], RECORD_VERSION);
        assert!(legacy.seal_totp(b"seed").is_err());

        let closed =
            PiiKeys::with_envelope([9u8; 32], Arc::clone(&kms) as Arc<dyn Kms>, None, false)
                .unwrap();
        assert!(closed.open(&old).is_err());
        assert!(closed.open(b"079123456789").is_err());
        let totp = closed.seal_totp(b"seed-value").unwrap();
        assert_eq!(
            crate::kms::envelope_meta(&totp).unwrap().key_id,
            crate::kms::TOTP_KEY_ID
        );
        assert_eq!(closed.open(&totp).unwrap(), b"seed-value");

        let window = PiiKeys::with_envelope(
            [9u8; 32],
            Arc::clone(&kms) as Arc<dyn Kms>,
            Some([7u8; 32]),
            true,
        )
        .unwrap();
        assert_eq!(window.open(&old).unwrap(), b"079123456789");
        assert!(window.open(b"plain-national-id").is_err());

        let fresh = closed.seal(b"079123456789").unwrap();
        assert_eq!(fresh[0], crate::kms::ENVELOPE_VERSION);
        assert_eq!(crate::kms::envelope_meta(&fresh).unwrap().version, 1);
        assert!(!fresh.windows(12).any(|window| window == b"079123456789"));
        assert_eq!(closed.open(&fresh).unwrap(), b"079123456789");

        assert_eq!(kms.rotate(crate::kms::FIELD_KEY_ID).unwrap(), 2);
        let newer = closed.seal(b"after-rotate").unwrap();
        assert_eq!(crate::kms::envelope_meta(&newer).unwrap().version, 2);
        assert_eq!(closed.open(&fresh).unwrap(), b"079123456789");
        assert_eq!(closed.open(&newer).unwrap(), b"after-rotate");

        assert!(PiiKeys::with_envelope([1u8; 32], kms, Some([1u8; 32]), true).is_err());
        assert!(legacy_read_flag(Some(" 1 ")));
        assert!(!legacy_read_flag(Some("true")));
        assert!(!legacy_read_flag(None));
    }

    fn local_kms() -> crate::kms::LocalKms {
        let kms = crate::kms::LocalKms::new();
        kms.create_key(crate::kms::FIELD_KEY_ID);
        kms.create_key(crate::kms::TOTP_KEY_ID);
        kms
    }
}
