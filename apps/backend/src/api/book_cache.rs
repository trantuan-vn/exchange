use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, RwLock};

use crate::models::domain::{EngineEvent, OrderbookSnapshot};

/// Latest broadcast book per market, for reads that must not touch the engine's own book.
#[derive(Clone, Default)]
pub struct BookCache {
    snapshots: Arc<RwLock<HashMap<String, OrderbookSnapshot>>>,
}

impl BookCache {
    /// Follows the engine's periodic `OrderbookSnapshot` events on `event_tx`.
    pub fn follow(event_tx: &broadcast::Sender<EngineEvent>) -> Self {
        let cache = Self::default();
        let snapshots = Arc::clone(&cache.snapshots);
        let mut events = event_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(EngineEvent::OrderbookSnapshot { orderbook }) => {
                        snapshots
                            .write()
                            .await
                            .insert(orderbook.market_id.clone(), orderbook);
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => break,
                }
            }
        });
        cache
    }

    pub async fn get(&self, market_id: &str) -> Option<OrderbookSnapshot> {
        self.snapshots.read().await.get(market_id).cloned()
    }
}
