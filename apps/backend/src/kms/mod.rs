//! Envelope encryption for sensitive fields.
//!
//! The process generates a DEK, encrypts the field locally, and asks the KMS
//! to wrap that DEK. The KEK never leaves the KMS: this module has no export
//! operation. Ledger balances are not in [`ENCRYPTED_OBJECTS`] and are not
//! accepted as a key id.

mod b64;

use aes_gcm::aead::generic_array::GenericArray;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::Aes256Gcm;
use rand::RngCore;

pub(crate) use b64::{decode as b64_decode, encode as b64_encode};

/// Vault Transit key that wraps DEKs for PII fields, document bytes, bank
/// account numbers, and withdrawal party snapshots.
pub const FIELD_KEY_ID: &str = "pii-field-encryption";

/// Separate Transit key for TOTP seeds. There is no TOTP column yet; seeds
/// must not be wrapped by [`FIELD_KEY_ID`].
pub const TOTP_KEY_ID: &str = "totp-seed-encryption";

pub const ENVELOPE_VERSION: u8 = 0x02;

const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const MAX_WRAPPED: usize = 4096;

/// Columns and objects whose bytes are sealed with [`FIELD_KEY_ID`].
/// `ledger_entries` amounts are numbers and stay outside this list.
pub const ENCRYPTED_OBJECTS: &[&str] = &[
    "party_attributes.ciphertext",
    "beneficial_owners.name_ciphertext",
    "beneficial_owners.id_ciphertext",
    "KYC_STORE document bytes (id_front, id_back, face, passport, registration, resolution)",
    "transfer_parties.ciphertext",
    "venue_bank_accounts.account_ciphertext",
    "client_bank_accounts.account_ciphertext",
    "api_keys.secret_ciphertext",
];

/// Not sealed with the PII DEK. HMAC columns are keyed hashes, not ciphertext.
pub const NOT_ENCRYPTED: &[&str] = &[
    "ledger_entries.debit",
    "ledger_entries.credit",
    "parties.id_hmac",
    "client_bank_accounts.account_hmac",
    "client_bank_accounts.name_hmac",
    "venue_bank_accounts.account_hmac",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KmsError {
    Unavailable,
    Denied,
    Rejected,
}

/// A DEK wrapped by the KMS. `ciphertext` is the KMS blob, not the DEK.
#[derive(Clone, PartialEq, Eq)]
pub struct WrappedDek {
    pub key_id: String,
    pub version: u32,
    pub ciphertext: Vec<u8>,
}

impl std::fmt::Debug for WrappedDek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WrappedDek")
            .field("key_id", &self.key_id)
            .field("version", &self.version)
            .field("ciphertext_len", &self.ciphertext.len())
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordMeta {
    pub key_id: String,
    pub version: u32,
}

/// Wrap and unwrap only. Implementations must not expose the KEK.
pub trait Kms: Send + Sync {
    fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<WrappedDek, KmsError>;
    fn unwrap(&self, wrapped: &WrappedDek) -> Result<[u8; 32], KmsError>;
    fn rotate(&self, key_id: &str) -> Result<u32, KmsError>;
}

/// `VENUE_ID=vn` may use an on-prem Vault Transit only, in an onshore region.
pub fn require_onshore_kms(
    region: Option<&str>,
    provider: Option<&str>,
) -> Result<(), &'static str> {
    match provider.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "" | "vault" | "vault-transit" | "onprem" | "on-prem" => {}
        _ => return Err("kms provider is not on-prem"),
    }
    match region.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "vn" | "vn-han" | "vn-hcm" | "vn-sgn" | "onprem" | "on-prem" => Ok(()),
        _ => Err("kms region is outside Vietnam"),
    }
}

pub fn allowed_key(key_id: &str) -> bool {
    (key_id == FIELD_KEY_ID || key_id == TOTP_KEY_ID) && !key_id.contains("ledger")
}

/// `vault:vN:` prefix written by Vault Transit. `None` when the blob is not one.
pub fn vault_ciphertext_version(ciphertext: &str) -> Option<u32> {
    let rest = ciphertext.strip_prefix("vault:v")?;
    let (version, _) = rest.split_once(':')?;
    if version.is_empty() || !version.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    version.parse().ok().filter(|version| *version > 0)
}

pub fn seal(kms: &dyn Kms, key_id: &str, plaintext: &[u8]) -> Result<Vec<u8>, KmsError> {
    if !allowed_key(key_id) {
        note_kms("wrap", "rejected-key", "rejected")?;
        return Err(KmsError::Rejected);
    }
    let mut dek = ZeroDek([0u8; 32]);
    rand::thread_rng().fill_bytes(&mut dek.0);
    let wrapped = match kms.wrap(key_id, &dek.0) {
        Ok(wrapped) => wrapped,
        Err(error) => {
            note_kms("wrap", key_id, kms_result(error))?;
            return Err(error);
        }
    };
    if wrapped.key_id != key_id || wrapped.version == 0 || wrapped.ciphertext.is_empty() {
        note_kms("wrap", key_id, "rejected")?;
        return Err(KmsError::Rejected);
    }
    if wrapped.ciphertext.len() > MAX_WRAPPED || key_id.len() > 64 {
        return Err(KmsError::Rejected);
    }
    let mut nonce = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce);
    let cipher = Aes256Gcm::new_from_slice(&dek.0).map_err(|_| KmsError::Rejected)?;
    let ciphertext = cipher
        .encrypt(GenericArray::from_slice(&nonce), plaintext)
        .map_err(|_| KmsError::Unavailable)?;
    drop(dek);

    let mut record = Vec::with_capacity(
        1 + 1 + key_id.len() + 4 + 2 + wrapped.ciphertext.len() + NONCE_LEN + ciphertext.len(),
    );
    record.push(ENVELOPE_VERSION);
    record.push(key_id.len() as u8);
    record.extend_from_slice(key_id.as_bytes());
    record.extend_from_slice(&wrapped.version.to_be_bytes());
    record.extend_from_slice(&(wrapped.ciphertext.len() as u16).to_be_bytes());
    record.extend_from_slice(&wrapped.ciphertext);
    record.extend_from_slice(&nonce);
    record.extend_from_slice(&ciphertext);
    note_kms("wrap", key_id, "ok")?;
    Ok(record)
}

pub fn open(kms: &dyn Kms, record: &[u8]) -> Result<Vec<u8>, KmsError> {
    let parsed = parse(record)?;
    if !allowed_key(&parsed.meta.key_id) {
        return Err(KmsError::Rejected);
    }
    let dek = match kms.unwrap(&parsed.wrapped) {
        Ok(dek) => ZeroDek(dek),
        Err(error) => {
            note_kms("unwrap", &parsed.meta.key_id, kms_result(error))?;
            return Err(error);
        }
    };
    let cipher = Aes256Gcm::new_from_slice(&dek.0).map_err(|_| KmsError::Rejected)?;
    let mut plain = cipher
        .decrypt(
            GenericArray::from_slice(&parsed.nonce),
            parsed.ciphertext.as_slice(),
        )
        .map_err(|_| KmsError::Rejected)?;
    drop(dek);
    if let Err(error) = note_kms("unwrap", &parsed.meta.key_id, "ok") {
        plain.fill(0);
        return Err(error);
    }
    Ok(plain)
}

fn note_kms(action: &str, key_id: &str, result: &str) -> Result<(), KmsError> {
    crate::assurance::accept_kms(action, key_id, result).map_err(|_| KmsError::Unavailable)
}

fn kms_result(error: KmsError) -> &'static str {
    match error {
        KmsError::Unavailable => "unavailable",
        KmsError::Denied => "denied",
        KmsError::Rejected => "rejected",
    }
}

pub fn envelope_meta(record: &[u8]) -> Option<RecordMeta> {
    parse(record).ok().map(|parsed| parsed.meta)
}

struct Parsed {
    meta: RecordMeta,
    wrapped: WrappedDek,
    nonce: [u8; NONCE_LEN],
    ciphertext: Vec<u8>,
}

fn parse(record: &[u8]) -> Result<Parsed, KmsError> {
    if record.first() != Some(&ENVELOPE_VERSION) {
        return Err(KmsError::Rejected);
    }
    let mut i = 1;
    let key_len = *record.get(i).ok_or(KmsError::Rejected)? as usize;
    i += 1;
    if key_len == 0 || key_len > 64 || record.len() < i + key_len + 4 + 2 {
        return Err(KmsError::Rejected);
    }
    let key_id = std::str::from_utf8(&record[i..i + key_len])
        .map_err(|_| KmsError::Rejected)?
        .to_string();
    if !key_id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(KmsError::Rejected);
    }
    i += key_len;
    let version = u32::from_be_bytes(
        record[i..i + 4]
            .try_into()
            .map_err(|_| KmsError::Rejected)?,
    );
    i += 4;
    if version == 0 {
        return Err(KmsError::Rejected);
    }
    let wrapped_len = u16::from_be_bytes(
        record[i..i + 2]
            .try_into()
            .map_err(|_| KmsError::Rejected)?,
    ) as usize;
    i += 2;
    if wrapped_len == 0
        || wrapped_len > MAX_WRAPPED
        || record.len() < i + wrapped_len + NONCE_LEN + TAG_LEN
    {
        return Err(KmsError::Rejected);
    }
    let ciphertext = record[i..i + wrapped_len].to_vec();
    i += wrapped_len;
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&record[i..i + NONCE_LEN]);
    let body = record[i + NONCE_LEN..].to_vec();
    Ok(Parsed {
        meta: RecordMeta {
            key_id: key_id.clone(),
            version,
        },
        wrapped: WrappedDek {
            key_id,
            version,
            ciphertext,
        },
        nonce,
        ciphertext: body,
    })
}

struct ZeroDek([u8; 32]);

impl Drop for ZeroDek {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

/// In-process KMS for tests. The KEK stays in the mutex and is not returned.
#[cfg(test)]
pub struct LocalKms {
    rings: std::sync::Mutex<std::collections::HashMap<String, Vec<[u8; 32]>>>,
}

#[cfg(test)]
impl LocalKms {
    pub fn new() -> Self {
        Self {
            rings: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub fn create_key(&self, key_id: &str) {
        let mut kek = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut kek);
        self.rings
            .lock()
            .expect("local kms")
            .insert(key_id.to_string(), vec![kek]);
    }

    pub fn with_fixed_kek(key_id: &str, kek: [u8; 32]) -> Self {
        let kms = Self::new();
        kms.rings
            .lock()
            .expect("local kms")
            .insert(key_id.to_string(), vec![kek]);
        kms
    }
}

#[cfg(test)]
impl std::fmt::Debug for LocalKms {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalKms(<redacted>)")
    }
}

#[cfg(test)]
impl Kms for LocalKms {
    fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<WrappedDek, KmsError> {
        let rings = self.rings.lock().expect("local kms");
        let ring = rings.get(key_id).ok_or(KmsError::Rejected)?;
        let (version, kek) = ring
            .iter()
            .enumerate()
            .last()
            .map(|(index, kek)| ((index as u32) + 1, kek))
            .ok_or(KmsError::Rejected)?;
        let blob = aes_wrap(kek, dek)?;
        Ok(WrappedDek {
            key_id: key_id.to_string(),
            version,
            ciphertext: blob,
        })
    }

    fn unwrap(&self, wrapped: &WrappedDek) -> Result<[u8; 32], KmsError> {
        let rings = self.rings.lock().expect("local kms");
        let ring = rings.get(&wrapped.key_id).ok_or(KmsError::Rejected)?;
        let kek = ring
            .get(wrapped.version.checked_sub(1).ok_or(KmsError::Rejected)? as usize)
            .ok_or(KmsError::Rejected)?;
        aes_unwrap(kek, &wrapped.ciphertext)
    }

    fn rotate(&self, key_id: &str) -> Result<u32, KmsError> {
        let mut rings = self.rings.lock().expect("local kms");
        let ring = rings.get_mut(key_id).ok_or(KmsError::Rejected)?;
        let mut kek = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut kek);
        ring.push(kek);
        Ok(ring.len() as u32)
    }
}

#[cfg(test)]
fn aes_wrap(kek: &[u8; 32], dek: &[u8; 32]) -> Result<Vec<u8>, KmsError> {
    let cipher = Aes256Gcm::new_from_slice(kek).map_err(|_| KmsError::Rejected)?;
    let mut nonce = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut nonce);
    let body = cipher
        .encrypt(GenericArray::from_slice(&nonce), dek.as_slice())
        .map_err(|_| KmsError::Unavailable)?;
    let mut out = Vec::with_capacity(1 + NONCE_LEN + body.len());
    out.push(0x01);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    Ok(out)
}

#[cfg(test)]
fn aes_unwrap(kek: &[u8; 32], blob: &[u8]) -> Result<[u8; 32], KmsError> {
    if blob.len() < 1 + NONCE_LEN + TAG_LEN || blob[0] != 0x01 {
        return Err(KmsError::Rejected);
    }
    let cipher = Aes256Gcm::new_from_slice(kek).map_err(|_| KmsError::Rejected)?;
    let plain = cipher
        .decrypt(
            GenericArray::from_slice(&blob[1..1 + NONCE_LEN]),
            &blob[1 + NONCE_LEN..],
        )
        .map_err(|_| KmsError::Rejected)?;
    plain.try_into().map_err(|_| KmsError::Rejected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    fn local() -> LocalKms {
        let kms = LocalKms::new();
        kms.create_key(FIELD_KEY_ID);
        kms.create_key(TOTP_KEY_ID);
        kms
    }

    #[test]
    fn onshore_regions_and_providers() {
        for region in [
            "vn", "VN", " vn-han ", "vn-hcm", "vn-sgn", "onprem", "on-prem",
        ] {
            assert!(require_onshore_kms(Some(region), None).is_ok(), "{region}");
        }
        for region in [
            "",
            "us-east-1",
            "ap-southeast-1",
            "eu-west-1",
            "global",
            "vn-us-east-1",
        ] {
            assert_eq!(
                require_onshore_kms(Some(region), Some("vault-transit")),
                Err("kms region is outside Vietnam")
            );
        }
        assert!(require_onshore_kms(None, None).is_err());
        assert_eq!(
            require_onshore_kms(Some("vn"), Some("aws-kms")),
            Err("kms provider is not on-prem")
        );
        assert_eq!(
            require_onshore_kms(Some("vn"), Some("gcp")),
            Err("kms provider is not on-prem")
        );
        assert!(require_onshore_kms(Some("onprem"), Some("vault")).is_ok());
    }

    #[test]
    fn encrypted_objects_are_not_the_ledger() {
        for object in ENCRYPTED_OBJECTS {
            assert!(!object.contains("ledger"), "{object}");
        }
        assert!(NOT_ENCRYPTED
            .iter()
            .any(|object| object.starts_with("ledger_entries")));
        assert!(!allowed_key("ledger-balances"));
        assert!(allowed_key(FIELD_KEY_ID));
        assert_ne!(FIELD_KEY_ID, TOTP_KEY_ID);
    }

    #[test]
    fn ledger_sources_do_not_call_the_pii_kms() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        for relative in ["ledger/mod.rs", "ledger/money.rs", "db/ledger.rs"] {
            let text = std::fs::read_to_string(root.join(relative)).unwrap();
            assert!(!text.contains("PiiKeys"), "{relative}");
            assert!(!text.contains("pii-field-encryption"), "{relative}");
            assert!(!text.contains("kms::"), "{relative}");
        }
    }

    #[test]
    fn rotation_writes_the_new_version_and_reads_the_old_one() {
        let kms = local();
        let first = seal(&kms, FIELD_KEY_ID, b"079123456789").unwrap();
        let meta = envelope_meta(&first).unwrap();
        assert_eq!(meta.key_id, FIELD_KEY_ID);
        assert_eq!(meta.version, 1);
        assert_eq!(first[0], ENVELOPE_VERSION);
        assert!(!first.windows(12).any(|window| window == b"079123456789"));

        let version = kms.rotate(FIELD_KEY_ID).unwrap();
        assert_eq!(version, 2);
        let second = seal(&kms, FIELD_KEY_ID, b"new-record").unwrap();
        assert_eq!(envelope_meta(&second).unwrap().version, 2);
        assert_ne!(first, second);
        assert_eq!(open(&kms, &first).unwrap(), b"079123456789");
        assert_eq!(open(&kms, &second).unwrap(), b"new-record");
    }

    #[test]
    fn totp_seed_uses_its_own_key_and_plaintext_is_not_a_dek() {
        let kms = local();
        let seen = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let recording = Recording {
            inner: kms,
            seen: Arc::clone(&seen),
        };
        let seed = b"totp-seed-value";
        let record = seal(&recording, TOTP_KEY_ID, seed).unwrap();
        assert_eq!(envelope_meta(&record).unwrap().key_id, TOTP_KEY_ID);
        assert_eq!(open(&recording, &record).unwrap(), seed);
        let field = seal(&recording, FIELD_KEY_ID, b"079123456789").unwrap();
        assert_ne!(
            envelope_meta(&field).unwrap().key_id,
            envelope_meta(&record).unwrap().key_id
        );
        for dek in seen.lock().expect("seen").iter() {
            assert_eq!(dek.len(), 32);
            assert!(!dek.windows(12).any(|window| window == b"079123456789"));
            assert!(!dek.windows(seed.len()).any(|window| window == seed));
        }
        assert!(seal(&recording, "ledger_entries", b"100").is_err());
    }

    #[test]
    fn missing_key_fails_closed_and_debug_hides_the_kek() {
        let kms = LocalKms::with_fixed_kek(FIELD_KEY_ID, [0xAB; 32]);
        assert_eq!(format!("{kms:?}"), "LocalKms(<redacted>)");
        assert!(!format!("{kms:?}").contains("abab"));
        let empty = LocalKms::new();
        assert_eq!(
            empty.wrap(FIELD_KEY_ID, &[7u8; 32]).unwrap_err(),
            KmsError::Rejected
        );
        let record = seal(&kms, FIELD_KEY_ID, b"secret").unwrap();
        let mut tampered = record.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(open(&kms, &tampered).is_err());
        assert!(open(&kms, b"079123456789").is_err());
    }

    #[test]
    fn workload_policies_wrap_without_export_or_rotate() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../deploy/vault/policies");
        for name in ["backend", "fiatd", "staff"] {
            let hcl = std::fs::read_to_string(root.join(format!("{name}.hcl"))).unwrap();
            for key in [FIELD_KEY_ID, TOTP_KEY_ID] {
                assert!(
                    hcl.contains(&format!("transit/encrypt/{key}")),
                    "{name} {key}"
                );
                assert!(
                    hcl.contains(&format!("transit/decrypt/{key}")),
                    "{name} {key}"
                );
            }
            assert!(!hcl.contains("transit/export"), "{name}");
            assert!(!hcl.contains("/rotate"), "{name}");
            assert!(!hcl.contains("transit/keys/"), "{name}");
        }
        for name in ["signer", "custodyd", "init", "migrate"] {
            let hcl = std::fs::read_to_string(root.join(format!("{name}.hcl"))).unwrap();
            assert!(!hcl.contains("transit/encrypt"), "{name}");
            assert!(!hcl.contains("transit/decrypt"), "{name}");
        }
    }

    #[test]
    fn hsm_module_has_no_admin_or_disk_api() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/hsm");
        for entry in std::fs::read_dir(&root).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for needle in [
                "File::create",
                "OpenOptions",
                "std::fs::write",
                "fn backup",
                "fn restore",
                "fn import",
            ] {
                assert!(
                    !text.contains(needle),
                    "{} contains {needle}",
                    path.display()
                );
            }
        }
    }

    struct Recording {
        inner: LocalKms,
        seen: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl Kms for Recording {
        fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<WrappedDek, KmsError> {
            self.seen.lock().expect("seen").push(dek.to_vec());
            self.inner.wrap(key_id, dek)
        }

        fn unwrap(&self, wrapped: &WrappedDek) -> Result<[u8; 32], KmsError> {
            self.inner.unwrap(wrapped)
        }

        fn rotate(&self, key_id: &str) -> Result<u32, KmsError> {
            self.inner.rotate(key_id)
        }
    }
}
