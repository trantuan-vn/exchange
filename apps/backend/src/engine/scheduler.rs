use std::collections::{HashMap, VecDeque};

use uuid::Uuid;

use crate::models::domain::EngineRequest;

struct Queued {
    seq: u64,
    request: EngineRequest,
}

/// Per-account queues. Cancels move ahead of that account's own places, never ahead of another account's head.
#[derive(Default)]
pub struct Scheduler {
    next_seq: u64,
    queues: HashMap<Uuid, VecDeque<Queued>>,
}

impl Scheduler {
    pub fn push(&mut self, request: EngineRequest) {
        let seq = self.next_seq;
        self.next_seq += 1;
        let account_id = request.account_id();
        let queue = self.queues.entry(account_id).or_default();
        if request.is_cancel() {
            let position = queue
                .iter()
                .position(|item| !item.request.is_cancel())
                .unwrap_or(queue.len());
            queue.insert(position, Queued { seq, request });
        } else {
            queue.push_back(Queued { seq, request });
        }
    }

    pub fn pop(&mut self) -> Option<EngineRequest> {
        let (account_id, _) = self
            .queues
            .iter()
            .filter_map(|(account_id, queue)| queue.front().map(|item| (*account_id, item.seq)))
            .min_by_key(|(_, seq)| *seq)?;
        let queue = self.queues.get_mut(&account_id)?;
        let item = queue.pop_front()?;
        if queue.is_empty() {
            self.queues.remove(&account_id);
        }
        Some(item.request)
    }

    pub fn len(&self) -> usize {
        self.queues.values().map(VecDeque::len).sum()
    }

    /// Depth per market label. Does not change queue order.
    pub fn depth_by_market(&self) -> Vec<(String, usize)> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for queue in self.queues.values() {
            for item in queue {
                let market = item.request.market_label().to_string();
                *counts.entry(market).or_insert(0) += 1;
            }
        }
        let mut rows: Vec<_> = counts.into_iter().collect();
        rows.sort_by(|left, right| left.0.cmp(&right.0));
        rows
    }
}
