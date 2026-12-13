//! Identity records for the `vn` venue: sealing, document storage, applications.

pub mod applications;
pub mod cli;
pub mod crypto;
pub mod documents;
pub mod object;
pub mod transfer;

use std::path::PathBuf;

use crate::errors::{ExchangeError, Result};
use crate::models::domain::{Account, AccountStatus};
use crate::venue;

pub use crypto::PiiKeys;

pub const MAX_REASON_CHARS: usize = 200;

/// Keys for a sealed book. `internal` has KYC disabled.
pub fn keys() -> Result<PiiKeys> {
    if venue::is_internal() {
        return Err(ExchangeError::KycDisabled);
    }
    PiiKeys::from_env()
}

/// `KYC_STORE` root. Document bytes never go to PostgreSQL.
pub fn store_root() -> Result<PathBuf> {
    if !venue::is_vn() {
        return Err(ExchangeError::KycDisabled);
    }
    match std::env::var("KYC_STORE") {
        Ok(value) if !value.trim().is_empty() => Ok(PathBuf::from(value.trim())),
        _ => Err(ExchangeError::KycDisabled),
    }
}

/// A session from another venue never reaches identity records.
pub fn ensure_own_venue(account: &Account) -> Result<()> {
    if account.venue_id != venue::id() {
        return Err(ExchangeError::Forbidden);
    }
    Ok(())
}

/// Only `draft` accounts may upload documents or submit an application.
pub fn ensure_can_submit(account: &Account) -> Result<()> {
    match account.status {
        AccountStatus::Draft => Ok(()),
        AccountStatus::InReview => Err(ExchangeError::ApplicationPending),
        other => Err(ExchangeError::InvalidParameter {
            message: format!("account status {other} cannot submit an application"),
        }),
    }
}

/// Staff decision reasons are read back by the customer, so they must not carry an id number.
pub fn validate_reason(reason: &str) -> std::result::Result<(), String> {
    if reason.chars().count() > MAX_REASON_CHARS {
        return Err(format!(
            "reason must be at most {MAX_REASON_CHARS} characters"
        ));
    }
    let mut run = 0;
    for c in reason.chars() {
        if c.is_ascii_digit() {
            run += 1;
            if run >= 9 {
                return Err("reason must not contain 9 consecutive digits".to_string());
            }
        } else {
            run = 0;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_rules() {
        assert!(validate_reason("missing back of id card").is_ok());
        assert!(validate_reason("call 12345678 back").is_ok());
        assert!(validate_reason("id 123456789 mismatch").is_err());
        assert!(validate_reason(&"a".repeat(201)).is_err());
        assert!(validate_reason(&"a".repeat(200)).is_ok());
    }
}
