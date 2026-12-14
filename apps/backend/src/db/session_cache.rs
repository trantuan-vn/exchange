//! One primary lookup per session hash while a miss is in flight.
//! Redis, when present, caches a hit for a few seconds. A dead Redis does not
//! turn into one primary query per request: waiters share the in-flight lookup.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{watch, Mutex};

use crate::errors::{ExchangeError, Result};
use crate::models::domain::Account;

const TTL: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub(crate) enum Shared {
    Live(Account),
    Missing,
    VenueMismatch,
    Failed(String),
}

enum Memory {
    Live(Instant, Account),
    Dead,
}

pub(crate) enum Cached {
    Miss,
    Hit(Option<Account>),
}

#[derive(Clone)]
pub struct SessionGate {
    inner: Arc<Inner>,
}

struct Inner {
    inflight: Mutex<HashMap<String, watch::Sender<Option<Shared>>>>,
    memory: Mutex<HashMap<String, Memory>>,
    by_account: Mutex<HashMap<Uuid, HashSet<String>>>,
    reads: AtomicU64,
    redis: Mutex<Option<redis::aio::ConnectionManager>>,
}

impl SessionGate {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                inflight: Mutex::new(HashMap::new()),
                memory: Mutex::new(HashMap::new()),
                by_account: Mutex::new(HashMap::new()),
                reads: AtomicU64::new(0),
                redis: Mutex::new(None),
            }),
        }
    }

    pub async fn attach_redis(&self, url: &str) {
        let Ok(client) = redis::Client::open(url) else {
            log::warn!("session cache: redis url rejected");
            return;
        };
        match tokio::time::timeout(
            Duration::from_secs(2),
            redis::aio::ConnectionManager::new(client),
        )
        .await
        {
            Ok(Ok(manager)) => {
                *self.inner.redis.lock().await = Some(manager);
            }
            _ => log::warn!("session cache: redis unavailable, coalescing in process"),
        }
    }

    pub fn primary_reads(&self) -> u64 {
        self.inner.reads.load(Ordering::SeqCst)
    }

    pub fn note_primary_read(&self) {
        self.inner.reads.fetch_add(1, Ordering::SeqCst);
    }

    pub async fn cached(&self, key: &str) -> Cached {
        {
            let memory = self.inner.memory.lock().await;
            if let Some(entry) = memory.get(key) {
                match entry {
                    Memory::Dead => return Cached::Hit(None),
                    Memory::Live(at, account) if at.elapsed() < TTL => {
                        return Cached::Hit(Some(account.clone()));
                    }
                    Memory::Live(_, _) => {}
                }
            }
        }
        let Some(manager) = self.inner.redis.lock().await.clone() else {
            return Cached::Miss;
        };
        let mut conn = manager;
        let raw: Option<String> = redis::cmd("GET")
            .arg(redis_key(key))
            .query_async(&mut conn)
            .await
            .ok()
            .flatten();
        let Some(raw) = raw else {
            return Cached::Miss;
        };
        if raw == "dead" {
            self.inner
                .memory
                .lock()
                .await
                .insert(key.to_string(), Memory::Dead);
            return Cached::Hit(None);
        }
        match serde_json::from_str::<Account>(&raw) {
            Ok(account) => {
                self.inner.memory.lock().await.insert(
                    key.to_string(),
                    Memory::Live(Instant::now(), account.clone()),
                );
                Cached::Hit(Some(account))
            }
            Err(_) => Cached::Miss,
        }
    }

    /// `(leader, receiver)`. The leader is the only caller that queries primary.
    pub async fn begin(&self, key: &str) -> (bool, watch::Receiver<Option<Shared>>) {
        let mut inflight = self.inner.inflight.lock().await;
        if let Some(tx) = inflight.get(key) {
            return (false, tx.subscribe());
        }
        let (tx, rx) = watch::channel(None);
        inflight.insert(key.to_string(), tx);
        (true, rx)
    }

    pub async fn wait(rx: &mut watch::Receiver<Option<Shared>>) -> Result<Option<Account>> {
        loop {
            if let Some(value) = rx.borrow().clone() {
                return map_shared(value);
            }
            rx.changed()
                .await
                .map_err(|_| ExchangeError::Internal("session lookup closed".into()))?;
        }
    }

    pub async fn finish(
        &self,
        key: &str,
        loaded: Result<Option<Account>>,
    ) -> Result<Option<Account>> {
        let dead = matches!(
            self.inner.memory.lock().await.get(key),
            Some(Memory::Dead)
        );
        let shared = if dead {
            Shared::Missing
        } else {
            match &loaded {
                Ok(Some(account)) => Shared::Live(account.clone()),
                Ok(None) => Shared::Missing,
                Err(ExchangeError::VenueMismatch) => Shared::VenueMismatch,
                Err(error) => Shared::Failed(error.to_string()),
            }
        };
        if let Shared::Live(account) = &shared {
            self.remember(key, account).await;
        }
        if let Some(tx) = self.inner.inflight.lock().await.get(key) {
            let _ = tx.send(Some(shared));
        }
        self.inner.inflight.lock().await.remove(key);
        if dead {
            Ok(None)
        } else {
            loaded
        }
    }

    /// Drop the cached hash before the caller responds.
    pub async fn invalidate(&self, token_hash: &[u8]) {
        let key = hex::encode(token_hash);
        self.inner
            .memory
            .lock()
            .await
            .insert(key.clone(), Memory::Dead);
        self.unlink_key(&key).await;
        if let Some(manager) = self.inner.redis.lock().await.clone() {
            let mut conn = manager;
            let _: redis::RedisResult<()> = redis::cmd("DEL")
                .arg(redis_key(&key))
                .query_async(&mut conn)
                .await;
        }
    }

    /// The account row changed. Drop cached sessions so the next request reads primary.
    pub async fn forget_account(&self, account_id: Uuid) {
        let keys = self
            .inner
            .by_account
            .lock()
            .await
            .remove(&account_id)
            .unwrap_or_default();
        if keys.is_empty() {
            return;
        }
        {
            let mut memory = self.inner.memory.lock().await;
            for key in &keys {
                memory.remove(key);
            }
        }
        let Some(manager) = self.inner.redis.lock().await.clone() else {
            return;
        };
        let mut conn = manager;
        for key in keys {
            let _: redis::RedisResult<()> = redis::cmd("DEL")
                .arg(redis_key(&key))
                .query_async(&mut conn)
                .await;
        }
    }

    async fn unlink_key(&self, key: &str) {
        let mut index = self.inner.by_account.lock().await;
        index.retain(|_, keys| {
            keys.remove(key);
            !keys.is_empty()
        });
    }

    async fn remember(&self, key: &str, account: &Account) {
        let mut memory = self.inner.memory.lock().await;
        if matches!(memory.get(key), Some(Memory::Dead)) {
            return;
        }
        memory.insert(
            key.to_string(),
            Memory::Live(Instant::now(), account.clone()),
        );
        drop(memory);
        self.inner
            .by_account
            .lock()
            .await
            .entry(account.id)
            .or_default()
            .insert(key.to_string());
        let Some(manager) = self.inner.redis.lock().await.clone() else {
            return;
        };
        let Ok(body) = serde_json::to_string(account) else {
            return;
        };
        let mut conn = manager;
        let _: redis::RedisResult<()> = redis::cmd("SET")
            .arg(redis_key(key))
            .arg(body)
            .arg("EX")
            .arg(TTL.as_secs() as i64)
            .query_async(&mut conn)
            .await;
    }
}

fn redis_key(key: &str) -> String {
    format!("sess:{key}")
}

fn map_shared(value: Shared) -> Result<Option<Account>> {
    match value {
        Shared::Live(account) => Ok(Some(account)),
        Shared::Missing => Ok(None),
        Shared::VenueMismatch => Err(ExchangeError::VenueMismatch),
        Shared::Failed(message) => Err(ExchangeError::Internal(message)),
    }
}
