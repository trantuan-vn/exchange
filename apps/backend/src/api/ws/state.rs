//! WebSocket connection state management

use std::collections::HashSet;
use tokio::time::Instant;

use crate::models::domain::EngineEvent;
use crate::models::domain::Subscription;

// ============================================================================
// SocketState - Shared connection state
// ============================================================================

/// Shared state for a WebSocket connection
pub(crate) struct SocketState {
    pub(crate) subscriptions: SubscriptionSet,
    pub(crate) last_pong: Instant,
    pub(crate) last_subscription_change: Instant,
    pub(crate) account_id: Option<uuid::Uuid>,
    pub(crate) signing_address: Option<String>,
}

impl SocketState {
    pub(crate) fn new() -> Self {
        Self {
            subscriptions: SubscriptionSet::new(),
            last_pong: Instant::now(),
            last_subscription_change: Instant::now(),
            account_id: None,
            signing_address: None,
        }
    }
}

// ============================================================================
// SubscriptionSet - Manages client subscriptions
// ============================================================================

/// Manages client subscriptions and determines which events to forward
#[derive(Debug, Default)]
pub(crate) struct SubscriptionSet {
    subs: HashSet<Subscription>,
}

impl SubscriptionSet {
    pub(crate) fn new() -> Self {
        Self {
            subs: HashSet::new(),
        }
    }

    pub(crate) fn subscribe(&mut self, sub: Subscription) -> bool {
        self.subs.insert(sub)
    }

    pub(crate) fn unsubscribe(&mut self, sub: &Subscription) -> bool {
        self.subs.remove(sub)
    }

    pub(crate) fn has_subscription(&self, sub: &Subscription) -> bool {
        self.subs.contains(sub)
    }

    pub(crate) fn wants_event(&self, event: &EngineEvent) -> bool {
        match event {
            EngineEvent::TradeExecuted { trade, .. } => {
                // Send to market trades subscription
                self.subs.contains(&Subscription::Trades {
                    market_id: trade.market_id.clone(),
                })
                // OR send to buyer's user fills subscription
                || self.subs.contains(&Subscription::UserFills {
                    account_id: trade.buyer_account_id,
                })
                || self.subs.contains(&Subscription::UserFills {
                    account_id: trade.seller_account_id,
                })
            }
            EngineEvent::OrderPlaced { order, .. } => {
                self.subs.contains(&Subscription::UserOrders {
                    account_id: order.account_id,
                })
            }
            EngineEvent::OrderCancelled { account_id, .. } => {
                self.subs.contains(&Subscription::UserOrders {
                    account_id: *account_id,
                })
            }
            EngineEvent::BalanceUpdated { balance } => {
                self.subs.contains(&Subscription::UserBalances {
                    account_id: balance.account_id,
                })
            }
            EngineEvent::OrderbookSnapshot { orderbook } => {
                self.subs.contains(&Subscription::Orderbook {
                    market_id: orderbook.market_id.clone(),
                })
            }
            // Routed by the authenticated account, not by a subscription.
            EngineEvent::TransferUpdated { .. } => false,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.subs.is_empty()
    }
}
