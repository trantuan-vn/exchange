//! Hardware boundary in front of the KEK.
//!
//! The crypto service calls [`HsmClient`]. HTTP handlers and the frontend do
//! not. Wrap and sign happen here. Partition backup, restore, and key import
//! are dual-control; they are not methods on this trait and they are not in
//! the UI. The runbook is `docs/core/12-runbook-ir-dr.md`.
//!
//! Nothing in this module writes key bytes to application disk. `fake` is an
//! in-memory harness for dev, test, and staging. `pkcs11` is the onshore
//! production adapter and fails closed until a device in Vietnam is attached.
//! Naming a PKCS#11 module does not load it and does not create a token.

mod bound;
mod fake;
mod pkcs11;

use std::sync::Arc;

pub(crate) use bound::HsmBoundKms;
pub(crate) use fake::FakeHsm;
pub(crate) use pkcs11::Pkcs11Hsm;

/// Authorization label for an unwrap. Not a withdrawal signature.
pub(crate) const UNWRAP_LABEL: &[u8] = b"cex-hsm-unwrap-v1";

/// Authorization label for a KMS rotate. This does not rotate an HSM key.
pub(crate) const ROTATE_LABEL: &[u8] = b"cex-hsm-rotate-v1";

pub(crate) const MAX_SIGN: usize = 4096;

const MIN_BLOB: usize = 1 + 12 + 16;
const MAX_BLOB: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HsmError {
    /// Device missing or down. Callers fail closed.
    Unavailable,
    /// Partition or role refused the call. Kept on the error so a device can
    /// refuse a role without the crypto service growing a success path.
    #[allow(dead_code)]
    Denied,
    /// Key id, blob, or message is not acceptable.
    Rejected,
}

/// Ciphertext produced inside the HSM. `ciphertext` is not the DEK.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HsmBlob {
    pub key_id: String,
    pub version: u32,
    pub ciphertext: Vec<u8>,
}

impl std::fmt::Debug for HsmBlob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HsmBlob")
            .field("key_id", &self.key_id)
            .field("version", &self.version)
            .field("ciphertext_len", &self.ciphertext.len())
            .finish()
    }
}

/// Wrap and sign inside the hardware boundary.
///
/// The KEK does not leave the implementor. There is no export, backup, or
/// key-import method: one process must not be able to meet quorum alone.
pub(crate) trait HsmClient: Send + Sync {
    fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<HsmBlob, HsmError>;
    fn unwrap(&self, blob: &HsmBlob) -> Result<[u8; 32], HsmError>;
    fn sign(&self, key_id: &str, message: &[u8]) -> Result<Vec<u8>, HsmError>;
}

pub(crate) struct AttachedHsm {
    pub client: Arc<dyn HsmClient>,
    /// `fake` or `pkcs11-unavailable`. Safe to log.
    pub label: &'static str,
}

impl std::fmt::Debug for AttachedHsm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AttachedHsm")
            .field("label", &self.label)
            .finish()
    }
}

/// Inputs that decide which adapter to attach. Values are not secrets.
/// `pin_in_environment` is only a flag; the pin itself is never stored here.
pub(crate) struct HsmSettings<'a> {
    pub provider: Option<&'a str>,
    pub region: Option<&'a str>,
    pub environment: Option<&'a str>,
    pub module: Option<&'a str>,
    pub slot: Option<&'a str>,
    pub key_file: Option<&'a str>,
    pub token_dir: Option<&'a str>,
    pub pin_file: Option<&'a str>,
    pub pin_in_environment: bool,
}

pub(crate) fn require_onshore_region(region: Option<&str>) -> Result<(), &'static str> {
    match region.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "vn" | "vn-han" | "vn-hcm" | "vn-sgn" | "onprem" | "on-prem" => Ok(()),
        _ => Err("hsm region is outside Vietnam"),
    }
}

/// Attach the HSM the KMS will call. Refuses key files, token directories,
/// and pins. Does not create any of those paths.
pub(crate) fn attach(settings: &HsmSettings<'_>) -> Result<AttachedHsm, &'static str> {
    if settings.pin_in_environment {
        return Err("hsm refuses a pin in the process environment");
    }
    if nonempty(settings.pin_file).is_some() {
        return Err("hsm refuses a pin file");
    }
    if nonempty(settings.key_file).is_some() {
        return Err("hsm refuses a key file on application disk");
    }
    if nonempty(settings.token_dir).is_some() {
        return Err("hsm refuses a token directory on application disk");
    }
    require_onshore_region(settings.region)?;
    let environment = settings
        .environment
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match settings
        .provider
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "fake" => attach_fake(&environment, settings.module),
        "pkcs11" => attach_pkcs11(&environment, settings.module, settings.slot),
        _ => Err("hsm provider is not onshore"),
    }
}

fn attach_fake(environment: &str, module: Option<&str>) -> Result<AttachedHsm, &'static str> {
    match environment {
        "dev" | "test" | "staging" => {}
        "production" => return Err("hsm provider fake is not a production device"),
        _ => return Err("hsm env is not set"),
    }
    if nonempty(module).is_some() {
        return Err("hsm provider fake does not load a module");
    }
    Ok(AttachedHsm {
        client: Arc::new(FakeHsm::with_dev_keys()),
        label: "fake",
    })
}

fn attach_pkcs11(
    environment: &str,
    module: Option<&str>,
    slot: Option<&str>,
) -> Result<AttachedHsm, &'static str> {
    match environment {
        "dev" | "test" | "staging" | "production" => {}
        _ => return Err("hsm env is not set"),
    }
    if let Some(module) = nonempty(module) {
        if looks_like_key_path(module) {
            return Err("hsm refuses a key file on application disk");
        }
    }
    let slot = parse_slot(slot)?;
    Ok(AttachedHsm {
        client: Arc::new(Pkcs11Hsm::absent(slot)),
        label: "pkcs11-unavailable",
    })
}

/// Read non-secret HSM config. A pin found in the environment is removed and
/// rejected; the value is not logged and is not forwarded to an adapter.
pub(crate) fn from_env() -> Result<AttachedHsm, &'static str> {
    let pin_in_environment = env_nonempty("HSM_PIN") || env_nonempty("PKCS11_PIN");
    std::env::remove_var("HSM_PIN");
    std::env::remove_var("PKCS11_PIN");
    let provider = std::env::var("HSM_PROVIDER").ok();
    let region = std::env::var("HSM_REGION").ok();
    let environment = std::env::var("HSM_ENV").ok();
    let module = std::env::var("HSM_MODULE").ok();
    let slot = std::env::var("HSM_SLOT").ok();
    let key_file = std::env::var("HSM_KEY_FILE").ok();
    let token_dir = std::env::var("HSM_TOKEN_DIR").ok();
    let pin_file = std::env::var("HSM_PIN_FILE").ok();
    attach(&HsmSettings {
        provider: provider.as_deref(),
        region: region.as_deref(),
        environment: environment.as_deref(),
        module: module.as_deref(),
        slot: slot.as_deref(),
        key_file: key_file.as_deref(),
        token_dir: token_dir.as_deref(),
        pin_file: pin_file.as_deref(),
        pin_in_environment,
    })
}

pub(crate) fn accept_wrap(key_id: &str, dek: &[u8; 32], blob: &HsmBlob) -> Result<(), HsmError> {
    if blob.key_id != key_id
        || blob.version == 0
        || blob.ciphertext.len() < MIN_BLOB
        || blob.ciphertext.len() > MAX_BLOB
        || blob
            .ciphertext
            .windows(dek.len())
            .any(|window| window == dek)
    {
        return Err(HsmError::Rejected);
    }
    Ok(())
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn env_nonempty(name: &str) -> bool {
    std::env::var(name)
        .ok()
        .is_some_and(|value| !value.trim().is_empty())
}

fn parse_slot(slot: Option<&str>) -> Result<u64, &'static str> {
    match nonempty(slot) {
        None => Ok(0),
        Some(value) => value.parse().map_err(|_| "hsm slot is not a number"),
    }
}

fn looks_like_key_path(path: &str) -> bool {
    let lower = path.trim().to_ascii_lowercase();
    let name = lower.rsplit(['/', '\\']).next().unwrap_or(lower.as_str());
    name.ends_with(".pem")
        || name.ends_with(".key")
        || name.ends_with(".der")
        || name.ends_with(".bin")
        || name.contains("softhsm")
}

#[cfg(test)]
mod tests {
    use super::bound::HsmKms;
    use super::*;
    use crate::kms::{self, Kms, KmsError, FIELD_KEY_ID, TOTP_KEY_ID};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn dev(provider: &str) -> HsmSettings<'_> {
        HsmSettings {
            provider: Some(provider),
            region: Some("vn"),
            environment: Some("dev"),
            module: None,
            slot: None,
            key_file: None,
            token_dir: None,
            pin_file: None,
            pin_in_environment: false,
        }
    }

    struct Counting {
        inner: kms::LocalKms,
        wraps: Arc<AtomicUsize>,
        unwraps: Arc<AtomicUsize>,
    }

    impl Kms for Counting {
        fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<kms::WrappedDek, KmsError> {
            self.wraps.fetch_add(1, Ordering::SeqCst);
            self.inner.wrap(key_id, dek)
        }

        fn unwrap(&self, wrapped: &kms::WrappedDek) -> Result<[u8; 32], KmsError> {
            self.unwraps.fetch_add(1, Ordering::SeqCst);
            self.inner.unwrap(wrapped)
        }

        fn rotate(&self, key_id: &str) -> Result<u32, KmsError> {
            self.inner.rotate(key_id)
        }
    }

    struct Echo;

    impl HsmClient for Echo {
        fn wrap(&self, key_id: &str, dek: &[u8; 32]) -> Result<HsmBlob, HsmError> {
            let mut ciphertext = vec![0x01; MIN_BLOB];
            ciphertext.extend_from_slice(dek);
            Ok(HsmBlob {
                key_id: key_id.to_string(),
                version: 1,
                ciphertext,
            })
        }

        fn unwrap(&self, _blob: &HsmBlob) -> Result<[u8; 32], HsmError> {
            Err(HsmError::Denied)
        }

        fn sign(&self, _key_id: &str, _message: &[u8]) -> Result<Vec<u8>, HsmError> {
            Err(HsmError::Denied)
        }
    }

    #[test]
    fn harness_kek_wraps_the_dek_and_hides_it() {
        let hsm = FakeHsm::with_fixed(FIELD_KEY_ID, [0xAB; 32], [0xCD; 32]);
        hsm.install_fixed(TOTP_KEY_ID, [0x11; 32], [0x22; 32]);
        let rendered = format!("{hsm:?}");
        assert_eq!(rendered, "FakeHsm(down=false, keys=<redacted>)");
        assert!(!rendered.contains("abab"));
        assert!(!rendered.contains("cdcd"));

        let kms = HsmKms::new(Arc::new(hsm.clone()));
        let national_id = b"079123456789";
        let record = kms::seal(&kms, FIELD_KEY_ID, national_id).unwrap();
        assert_eq!(record[0], kms::ENVELOPE_VERSION);
        assert_eq!(kms::envelope_meta(&record).unwrap().key_id, FIELD_KEY_ID);
        assert!(!record.windows(12).any(|window| window == national_id));
        assert_eq!(kms::open(&kms, &record).unwrap(), national_id);

        let totp = kms::seal(&kms, TOTP_KEY_ID, b"totp-seed-value").unwrap();
        assert_ne!(
            kms::envelope_meta(&totp).unwrap().key_id,
            kms::envelope_meta(&record).unwrap().key_id
        );
        assert!(kms::seal(&kms, "ledger_entries", b"100").is_err());
        assert_eq!(kms.rotate(FIELD_KEY_ID).unwrap_err(), KmsError::Denied);
        assert_eq!(kms::open(&kms, &record).unwrap(), national_id);
        let signature = hsm.sign(FIELD_KEY_ID, UNWRAP_LABEL).unwrap();
        assert_eq!(signature.len(), 32);
        assert_eq!(hsm.sign(FIELD_KEY_ID, UNWRAP_LABEL).unwrap(), signature);
        assert_ne!(hsm.sign(FIELD_KEY_ID, b"other").unwrap(), signature);
        assert_eq!(hsm.sign(FIELD_KEY_ID, b"").unwrap_err(), HsmError::Rejected);

        let blob = hsm.wrap(FIELD_KEY_ID, &[7u8; 32]).unwrap();
        let blob_debug = format!("{blob:?}");
        assert!(blob_debug.contains("ciphertext_len"));
        assert!(!blob_debug.contains(&hex_dek()));
        let mut tampered = blob.clone();
        let last = tampered.ciphertext.len() - 1;
        tampered.ciphertext[last] ^= 1;
        assert_eq!(hsm.unwrap(&tampered).unwrap_err(), HsmError::Rejected);
    }

    #[test]
    fn lost_hsm_fails_closed_without_touching_the_kms_or_disk() {
        let hsm = FakeHsm::with_dev_keys();
        let wraps = Arc::new(AtomicUsize::new(0));
        let unwraps = Arc::new(AtomicUsize::new(0));
        let bound = HsmBoundKms::new(
            Counting {
                inner: local_kms(),
                wraps: Arc::clone(&wraps),
                unwraps: Arc::clone(&unwraps),
            },
            Arc::new(hsm.clone()),
        );
        let record = kms::seal(&bound, FIELD_KEY_ID, b"079123456789").unwrap();
        assert_eq!(unwraps.load(Ordering::SeqCst), 0);
        assert_eq!(kms::open(&bound, &record).unwrap(), b"079123456789");
        assert_eq!(Kms::rotate(&bound, FIELD_KEY_ID).unwrap(), 2);
        let second = kms::seal(&bound, FIELD_KEY_ID, b"after").unwrap();
        assert_eq!(kms::envelope_meta(&second).unwrap().version, 2);
        assert_eq!(kms::open(&bound, &record).unwrap(), b"079123456789");
        assert_eq!(kms::open(&bound, &second).unwrap(), b"after");
        let wraps_before_loss = wraps.load(Ordering::SeqCst);
        let unwraps_before_loss = unwraps.load(Ordering::SeqCst);

        hsm.mark_unavailable();
        assert_eq!(
            bound.wrap(FIELD_KEY_ID, &[9u8; 32]).unwrap_err(),
            KmsError::Unavailable
        );
        assert_eq!(
            kms::open(&bound, &record).unwrap_err(),
            KmsError::Unavailable
        );
        assert_eq!(
            bound.rotate(FIELD_KEY_ID).unwrap_err(),
            KmsError::Unavailable
        );
        assert_eq!(wraps.load(Ordering::SeqCst), wraps_before_loss);
        assert_eq!(unwraps.load(Ordering::SeqCst), unwraps_before_loss);
        assert_eq!(
            hsm.wrap("ledger_entries", &[1u8; 32]).unwrap_err(),
            HsmError::Unavailable
        );

        let harness = HsmKms::new(Arc::new(hsm));
        assert_eq!(
            harness.wrap(FIELD_KEY_ID, &[9u8; 32]).unwrap_err(),
            KmsError::Unavailable
        );
        assert_eq!(
            kms::open(&harness, &record).unwrap_err(),
            KmsError::Unavailable
        );

        let path = std::env::temp_dir().join(format!(
            "hsm-refused-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        assert!(!path.exists());
        let mut refused = dev("fake");
        let path_string = path.to_string_lossy().into_owned();
        refused.key_file = Some(path_string.as_str());
        assert_eq!(
            attach(&refused).unwrap_err(),
            "hsm refuses a key file on application disk"
        );
        assert!(!path.exists());
    }

    #[test]
    fn echoed_dek_is_rejected_before_the_inner_kms() {
        let wraps = Arc::new(AtomicUsize::new(0));
        let bound = HsmBoundKms::new(
            Counting {
                inner: local_kms(),
                wraps: Arc::clone(&wraps),
                unwraps: Arc::new(AtomicUsize::new(0)),
            },
            Arc::new(Echo),
        );
        assert_eq!(
            bound.wrap(FIELD_KEY_ID, &[4u8; 32]).unwrap_err(),
            KmsError::Rejected
        );
        assert_eq!(wraps.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn onshore_harness_and_absent_device() {
        for region in [
            "vn", "VN", " vn-han ", "vn-hcm", "vn-sgn", "onprem", "on-prem",
        ] {
            let mut settings = dev("fake");
            settings.region = Some(region);
            assert_eq!(attach(&settings).unwrap().label, "fake", "{region}");
        }
        for region in ["", "us-east-1", "ap-southeast-1", "eu-west-1", "global"] {
            let mut settings = dev("pkcs11");
            settings.region = Some(region);
            assert_eq!(
                attach(&settings).unwrap_err(),
                "hsm region is outside Vietnam",
                "{region}"
            );
        }
        for provider in ["", "aws-cloudhsm", "softhsm", "turnkey", "file", "gcp"] {
            let settings = dev(provider);
            assert_eq!(
                attach(&settings).unwrap_err(),
                "hsm provider is not onshore",
                "{provider}"
            );
        }

        let mut production = dev("fake");
        production.environment = Some("production");
        assert_eq!(
            attach(&production).unwrap_err(),
            "hsm provider fake is not a production device"
        );
        let mut missing = dev("fake");
        missing.environment = None;
        assert_eq!(attach(&missing).unwrap_err(), "hsm env is not set");

        let mut pkcs = dev("pkcs11");
        pkcs.environment = Some("production");
        pkcs.module = Some("/opt/hsm/libpkcs11.so");
        pkcs.slot = Some("1");
        let attached = attach(&pkcs).unwrap();
        assert_eq!(attached.label, "pkcs11-unavailable");
        assert_eq!(
            attached.client.wrap(FIELD_KEY_ID, &[1u8; 32]).unwrap_err(),
            HsmError::Unavailable
        );
        assert_eq!(
            attached
                .client
                .sign(FIELD_KEY_ID, UNWRAP_LABEL)
                .unwrap_err(),
            HsmError::Unavailable
        );
        assert_eq!(
            attached
                .client
                .wrap("ledger_entries", &[1u8; 32])
                .unwrap_err(),
            HsmError::Rejected
        );

        let mut key_module = dev("pkcs11");
        key_module.module = Some("/var/tokens/softhsm/key.pem");
        assert_eq!(
            attach(&key_module).unwrap_err(),
            "hsm refuses a key file on application disk"
        );
        let mut token = dev("fake");
        token.token_dir = Some("/tmp/tokens");
        assert_eq!(
            attach(&token).unwrap_err(),
            "hsm refuses a token directory on application disk"
        );
        let mut pin = dev("pkcs11");
        pin.pin_in_environment = true;
        assert_eq!(
            attach(&pin).unwrap_err(),
            "hsm refuses a pin in the process environment"
        );
        let mut pin_file = dev("pkcs11");
        pin_file.pin_file = Some("/run/hsm.pin");
        assert_eq!(attach(&pin_file).unwrap_err(), "hsm refuses a pin file");
        let mut slot = dev("pkcs11");
        slot.slot = Some("nope");
        assert_eq!(attach(&slot).unwrap_err(), "hsm slot is not a number");
    }

    #[test]
    fn api_frontend_and_ledger_cannot_call_the_hsm() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for relative in ["src/api", "src/ledger", "../frontend/src"] {
            let mut hit = None;
            walk(&manifest.join(relative), &mut hit);
            assert!(
                hit.is_none(),
                "hsm referenced from {}",
                hit.unwrap().display()
            );
        }
    }

    fn local_kms() -> kms::LocalKms {
        let kms = kms::LocalKms::new();
        kms.create_key(FIELD_KEY_ID);
        kms.create_key(TOTP_KEY_ID);
        kms
    }

    fn hex_dek() -> String {
        "0707070707070707070707070707070707070707070707070707070707070707".to_string()
    }

    fn walk(root: &Path, hit: &mut Option<PathBuf>) {
        if hit.is_some() || !root.exists() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(root) else {
            return;
        };
        for entry in entries.flatten() {
            if hit.is_some() {
                return;
            }
            let path = entry.path();
            if path.is_dir() {
                walk(&path, hit);
                continue;
            }
            let ext = path.extension().and_then(|ext| ext.to_str());
            if !matches!(ext, Some("rs" | "ts" | "tsx")) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if text.contains("HsmClient")
                || text.contains("crate::hsm")
                || text.contains("hsm::attach")
            {
                *hit = Some(path);
            }
        }
    }
}
