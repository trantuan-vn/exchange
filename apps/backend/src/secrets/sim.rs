//! In-process Vault: the dev/test stand-in. Policies are the workload plan.
//! Audit rows record the path and the result, never the value. If the audit
//! sink fails, the read fails and the value stays in the store.

#![cfg_attr(not(test), allow(dead_code))]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{secret_read_line, Error, SecretRead, Workload};

struct Issued {
    workload: Workload,
    expires: Instant,
}

pub(crate) struct SimVault {
    secrets: Mutex<HashMap<String, HashMap<String, String>>>,
    sessions: Mutex<HashMap<String, Issued>>,
    seq: AtomicU64,
    audit: Mutex<Vec<String>>,
    audit_broken: AtomicBool,
    deny_database_creds: AtomicBool,
}

impl SimVault {
    pub(crate) fn new() -> Self {
        Self {
            secrets: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
            seq: AtomicU64::new(1),
            audit: Mutex::new(Vec::new()),
            audit_broken: AtomicBool::new(false),
            deny_database_creds: AtomicBool::new(false),
        }
    }

    pub(crate) fn insert(&self, path: &str, fields: HashMap<String, String>) {
        self.secrets
            .lock()
            .expect("sim vault")
            .insert(path.to_string(), fields);
    }

    pub(crate) fn break_audit(&self) {
        self.audit_broken.store(true, Ordering::SeqCst);
    }

    pub(crate) fn deny_database_creds(&self) {
        self.deny_database_creds.store(true, Ordering::SeqCst);
    }

    pub(crate) fn session(&self, workload: Workload) -> SimSession<'_> {
        self.session_for(workload, Duration::from_secs(3600))
    }

    pub(crate) fn session_for(&self, workload: Workload, ttl: Duration) -> SimSession<'_> {
        let token = format!("sim-{}", self.seq.fetch_add(1, Ordering::SeqCst));
        let expires = if ttl.is_zero() {
            Instant::now() - Duration::from_secs(1)
        } else {
            Instant::now() + ttl
        };
        self.sessions
            .lock()
            .expect("sim vault")
            .insert(token.clone(), Issued { workload, expires });
        SimSession { vault: self, token }
    }

    pub(crate) fn audit_text(&self) -> String {
        self.audit.lock().expect("sim vault").join("\n")
    }

    fn record(&self, line: String) -> Result<(), Error> {
        if self.audit_broken.load(Ordering::SeqCst) {
            return Err(Error::Audit);
        }
        if crate::assurance::accept_vault_line(&line).is_err() {
            return Err(Error::Audit);
        }
        self.audit.lock().expect("sim vault").push(line);
        Ok(())
    }
}

pub(crate) struct SimSession<'a> {
    vault: &'a SimVault,
    token: String,
}

impl SecretRead for SimSession<'_> {
    async fn read(&self, path: &str) -> Result<HashMap<String, String>, Error> {
        let issued = self
            .vault
            .sessions
            .lock()
            .expect("sim vault")
            .get(&self.token)
            .map(|issued| (issued.workload, issued.expires));
        let Some((workload, expires)) = issued else {
            self.vault.record(secret_read_line(path, "deny"))?;
            return Err(Error::Denied {
                path: path.to_string(),
            });
        };
        if expires <= Instant::now() {
            self.vault.record(secret_read_line(path, "expired"))?;
            return Err(Error::Expired);
        }
        if path.starts_with("database/creds/")
            && self.vault.deny_database_creds.load(Ordering::SeqCst)
        {
            self.vault.record(secret_read_line(path, "deny"))?;
            return Err(Error::Denied {
                path: path.to_string(),
            });
        }
        if !workload.allows(path) {
            self.vault.record(secret_read_line(path, "deny"))?;
            return Err(Error::Denied {
                path: path.to_string(),
            });
        }
        let present = self
            .vault
            .secrets
            .lock()
            .expect("sim vault")
            .contains_key(path);
        // Audit before copying the value out. A failed sink returns nothing.
        self.vault.record(secret_read_line(
            path,
            if present { "ok" } else { "missing" },
        ))?;
        self.vault
            .secrets
            .lock()
            .expect("sim vault")
            .get(path)
            .cloned()
            .ok_or_else(|| Error::NotFound {
                path: path.to_string(),
            })
    }
}
