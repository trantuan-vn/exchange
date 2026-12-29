//! Custody of chain assets (spec 03-giai-doan-c.md). Deposits move through `suspense`, withdrawals
//! lock in the ledger before anything signs, and reconciliation halts one asset at a time.
//!
//! The matching engine never calls into this module. `backend` uses the request and cancel paths,
//! `custodyd` runs [`tick`], and only the `signer` binary (feature `hot-signer`) signs.
//! The signer talks to the onshore MPC coordinator. This module does not hold key shares.

pub mod adapter;
pub mod addresses;
pub mod beneficiary;
pub mod chain;
pub mod deposits;
pub mod notify;
pub mod policy;
pub mod recon;
pub mod tick;
pub mod transfers;
pub mod withdrawals;

#[cfg(feature = "hot-signer")]
pub mod mpc;
#[cfg(feature = "hot-signer")]
pub mod signer;
#[cfg(feature = "test-tools")]
pub mod sim;

pub use tick::{tick, tick_declared};

use sqlx::postgres::PgRow;
use sqlx::Row;

use crate::errors::{ExchangeError, Result};

/// A `NUMERIC(39,0)` column selected as `::TEXT`.
pub(crate) fn atoms(row: &PgRow, column: &str) -> Result<u128> {
    let text: String = row.try_get(column)?;
    text.parse()
        .map_err(|_| ExchangeError::Internal(format!("{column} is not a non-negative integer")))
}

/// A signed `NUMERIC` aggregate selected as `::TEXT`.
pub(crate) fn signed_atoms(row: &PgRow, column: &str) -> Result<i128> {
    let text: String = row.try_get(column)?;
    text.parse()
        .map_err(|_| ExchangeError::Internal(format!("{column} is not an integer")))
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}
