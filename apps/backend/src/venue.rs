//! Process-scoped venue. One process serves one book. Tests may switch it.

use std::sync::Mutex;

use crate::errors::ExchangeError;

static VENUE_ID: Mutex<Option<&'static str>> = Mutex::new(None);

pub const INTERNAL: &str = "internal";
pub const VN: &str = "vn";

/// Resolve `VENUE_ID` from the environment. Defaults to `internal`.
pub fn id() -> &'static str {
    let mut slot = VENUE_ID.lock().expect("venue lock");
    if let Some(value) = *slot {
        return value;
    }
    let raw = std::env::var("VENUE_ID").unwrap_or_else(|_| INTERNAL.to_string());
    let leaked: &'static str = Box::leak(raw.trim().to_ascii_lowercase().into_boxed_str());
    *slot = Some(leaked);
    leaked
}

/// Replace the cached venue. The previous value stays allocated for this process.
#[cfg(any(test, feature = "test-tools"))]
pub fn set_for_test(venue: &str) {
    let leaked: &'static str = Box::leak(venue.trim().to_ascii_lowercase().into_boxed_str());
    *VENUE_ID.lock().expect("venue lock") = Some(leaked);
}

pub fn is_vn() -> bool {
    id() == VN
}

pub fn is_internal() -> bool {
    id() == INTERNAL
}

/// Keys required only when the process serves the Vietnam venue.
pub fn require_vn_secrets() -> Result<(), ExchangeError> {
    if !is_vn() {
        return Ok(());
    }
    for name in ["PII_KEY", "PII_HMAC_KEY", "KYC_STORE"] {
        let value = std::env::var(name).map_err(|_| ExchangeError::KycDisabled)?;
        if name.ends_with("_KEY") {
            let bytes = hex::decode(value.trim()).map_err(|_| ExchangeError::InvalidParameter {
                message: format!("{name} must be 64 hex characters"),
            })?;
            if bytes.len() != 32 {
                return Err(ExchangeError::InvalidParameter {
                    message: format!("{name} must decode to 32 bytes"),
                });
            }
        } else if value.trim().is_empty() {
            return Err(ExchangeError::KycDisabled);
        }
    }
    let seal_key = std::env::var("PII_KEY").unwrap_or_default();
    let hmac_key = std::env::var("PII_HMAC_KEY").unwrap_or_default();
    if seal_key.trim().eq_ignore_ascii_case(hmac_key.trim()) {
        return Err(ExchangeError::InvalidParameter {
            message: "PII_KEY and PII_HMAC_KEY must differ".to_string(),
        });
    }
    Ok(())
}
