//! Argument parsing for the staff CLIs `kyc_decide`, `screening_record` and `kyc_view`.
//! They trust the host and its database role; staff login and two-person review come later.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Context, Result};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::ExchangeError;

/// `CODE: message`, so scripts can match the same codes the API returns.
pub fn coded(error: ExchangeError) -> anyhow::Error {
    anyhow!("{}: {}", error.error_code(), error)
}

/// `--name value` pairs. Every flag takes exactly one value and may appear once.
pub struct Flags {
    values: HashMap<String, String>,
}

impl Flags {
    pub fn parse(args: impl IntoIterator<Item = String>, allowed: &[&str]) -> Result<Self> {
        let mut values = HashMap::new();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let name = arg
                .strip_prefix("--")
                .ok_or_else(|| anyhow!("unexpected argument {arg}"))?
                .to_string();
            if !allowed.contains(&name.as_str()) {
                bail!("unknown flag --{name}");
            }
            let value = args
                .next()
                .ok_or_else(|| anyhow!("--{name} needs a value"))?;
            if values.insert(name.clone(), value).is_some() {
                bail!("--{name} given twice");
            }
        }
        Ok(Self { values })
    }

    pub fn from_env(allowed: &[&str]) -> Result<Self> {
        Self::parse(std::env::args().skip(1), allowed)
    }

    pub fn optional(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn required(&self, name: &str) -> Result<&str> {
        self.optional(name)
            .ok_or_else(|| anyhow!("missing --{name}"))
    }

    pub fn uuid(&self, name: &str) -> Result<Uuid> {
        self.required(name)?
            .parse()
            .with_context(|| format!("--{name} must be a UUID"))
    }
}

/// Load `.env` like the server. Call before anything reads `VENUE_ID`.
pub fn init() {
    let _ = dotenvy::from_path(".env.defaults");
    let _ = dotenvy::from_path_override(".env");
    crate::secrets::scrub_process_env();
    env_logger::init();
}

/// Connect to PostgreSQL only and check the actor is staff of the process venue.
pub async fn connect_as_staff(actor: Uuid) -> Result<Db> {
    let material = crate::secrets::open(crate::secrets::Workload::Staff).await?;
    if let Some((seal, hmac)) = material.pii() {
        crate::kyc::crypto::PiiKeys::install_process_keys(seal.expose(), hmac.expose())
            .map_err(coded)?;
    }
    let db = Db::connect_material(&material).await?;
    if !db.staff_on_venue(actor).await? {
        bail!(
            "actor {actor} is not a staff member of venue {}",
            crate::venue::id()
        );
    }
    Ok(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_pairs() {
        let flags = Flags::parse(
            args(&["--actor", "a", "--reason", "two words"]),
            &["actor", "reason"],
        )
        .unwrap();
        assert_eq!(flags.required("actor").unwrap(), "a");
        assert_eq!(flags.optional("reason"), Some("two words"));
        assert!(flags.required("status").is_err());
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Flags::parse(args(&["--actor"]), &["actor"]).is_err());
        assert!(Flags::parse(args(&["--other", "x"]), &["actor"]).is_err());
        assert!(Flags::parse(args(&["actor", "x"]), &["actor"]).is_err());
        assert!(Flags::parse(args(&["--actor", "x", "--actor", "y"]), &["actor"]).is_err());
    }
}
