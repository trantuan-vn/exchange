pub mod command;
pub mod executor;
pub mod gates;
pub mod matcher;
pub mod math;
pub mod orderbook;
pub mod pnl;
pub mod scheduler;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{broadcast, mpsc, RwLock};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::db::events::DanglingCommand;
use crate::db::Db;
use crate::errors::ExchangeError;
use crate::metrics;
use crate::models::domain::{
    CancelAllCommand, CancelCommand, CommandBody, EngineEvent, EngineRequest, OrderStatus,
    OrderType, PlaceCommand, Side,
};

use orderbook::Orderbooks;
use scheduler::Scheduler;

pub struct MatchingEngine {
    db: Db,
    orderbooks: Arc<RwLock<Orderbooks>>,
    engine_rx: mpsc::Receiver<EngineRequest>,
    event_tx: broadcast::Sender<EngineEvent>,
}

impl MatchingEngine {
    pub fn new(
        db: Db,
        engine_rx: mpsc::Receiver<EngineRequest>,
        event_tx: broadcast::Sender<EngineEvent>,
    ) -> Self {
        metrics::install();
        Self {
            db,
            orderbooks: Arc::new(RwLock::new(Orderbooks::new())),
            engine_rx,
            event_tx,
        }
    }

    pub async fn run(mut self) {
        if let Err(error) = self.recover().await {
            log::error!("engine recovery failed: {error}");
            std::process::exit(1);
        }
        let snapshot_handle = self.spawn_snapshot_broadcaster();
        let mut scheduler = Scheduler::default();
        while let Some(request) = self.engine_rx.recv().await {
            metrics::inc_intake(request.market_label());
            scheduler.push(request);
            while let Ok(request) = self.engine_rx.try_recv() {
                metrics::inc_intake(request.market_label());
                scheduler.push(request);
            }
            observe_queue(&scheduler);
            while let Some(request) = scheduler.pop() {
                observe_queue(&scheduler);
                let started = Instant::now();
                let kind = request.kind();
                let observed = match request {
                    EngineRequest::Place(command) => self.handle_place(command, false).await,
                    EngineRequest::Cancel(command) => self.handle_cancel(command, false).await,
                    EngineRequest::CancelAll(command) => {
                        self.handle_cancel_all(command, false).await
                    }
                    EngineRequest::DropResting {
                        market_id,
                        order_ids,
                    } => {
                        let mut books = self.orderbooks.write().await;
                        let book = books.get_or_create(&market_id);
                        for order_id in order_ids {
                            book.remove_order(order_id);
                        }
                        None
                    }
                };
                if let Some(result) = observed {
                    metrics::observe_command(
                        kind,
                        result_name(result),
                        started.elapsed().as_secs_f64(),
                    );
                }
                self.record_depth().await;
                while let Ok(request) = self.engine_rx.try_recv() {
                    metrics::inc_intake(request.market_label());
                    scheduler.push(request);
                }
                observe_queue(&scheduler);
            }
        }
        snapshot_handle.abort();
    }

    async fn recover(&mut self) -> Result<(), ExchangeError> {
        let orders = self.db.list_open_orders().await?;
        let buy_ids: Vec<Uuid> = orders
            .iter()
            .filter(|order| order.side == Side::Buy)
            .map(|order| order.id)
            .collect();
        let fills = self.db.buy_fill_sizes(&buy_ids).await?;
        let mut match_keys: HashMap<Uuid, Vec<Vec<u8>>> = HashMap::new();
        for order in &orders {
            if !match_keys.contains_key(&order.account_id) {
                let keys = self.db.account_match_keys(order.account_id).await?;
                match_keys.insert(order.account_id, keys);
            }
        }
        let mut books = self.orderbooks.write().await;
        for mut order in orders {
            order.lock_price = order.price;
            order.match_keys = match_keys
                .get(&order.account_id)
                .cloned()
                .unwrap_or_default();
            if order.side == Side::Buy {
                let market = self.db.get_market(&order.market_id).await?;
                let base = self.db.get_token(&market.base_ticker).await?;
                let original = math::quote_amount(order.price, order.size, base.decimals)?;
                let released: u128 = fills
                    .get(&order.id)
                    .map(|sizes| {
                        sizes
                            .iter()
                            .map(|size| {
                                math::quote_amount(order.price, *size, base.decimals).unwrap_or(0)
                            })
                            .sum()
                    })
                    .unwrap_or(0);
                if released > original {
                    log::error!("buy order {} released more quote than it locked", order.id);
                    std::process::exit(1);
                }
                order.quote_locked = original - released;
            }
            let book = books.get_or_create(&order.market_id);
            book.add_order(order);
        }
        drop(books);

        let dangling = self.db.dangling_received().await?;
        for command in dangling {
            let DanglingCommand {
                command_id,
                kind,
                account_id,
                market_id,
                request,
                origin,
            } = command;
            metrics::inc_replayed();
            let observed = match kind.as_str() {
                "place" => {
                    let CommandBody::Place {
                        market_id,
                        side,
                        order_type,
                        price,
                        size,
                    } = request.clone()
                    else {
                        return Err(ExchangeError::InvalidParameter {
                            message: "dangling place has the wrong body".to_string(),
                        });
                    };
                    let price = price.parse().map_err(|_| ExchangeError::InvalidPrice)?;
                    let size = size.parse().map_err(|_| ExchangeError::InvalidSize)?;
                    self.handle_place(
                        PlaceCommand {
                            command_id,
                            account_id,
                            order_id: Uuid::new_v4(),
                            market_id,
                            side,
                            order_type,
                            price,
                            size,
                            request,
                            ip: origin.ip,
                            device_id: origin.device_id,
                            source: origin.source,
                            response_tx: None,
                        },
                        true,
                    )
                    .await
                }
                "cancel" => {
                    let CommandBody::Cancel { order_id } = &request else {
                        return Err(ExchangeError::InvalidParameter {
                            message: "dangling cancel has the wrong body".to_string(),
                        });
                    };
                    let order_id = Uuid::parse_str(order_id)?;
                    self.handle_cancel(
                        CancelCommand {
                            command_id,
                            account_id,
                            order_id,
                            request,
                            ip: origin.ip,
                            device_id: origin.device_id,
                            response_tx: None,
                        },
                        true,
                    )
                    .await
                }
                "cancel_all" => {
                    let market_id = match &request {
                        CommandBody::CancelAll { market_id } => market_id.clone(),
                        _ => None,
                    };
                    self.handle_cancel_all(
                        CancelAllCommand {
                            command_id,
                            account_id,
                            market_id,
                            request,
                            ip: origin.ip,
                            device_id: origin.device_id,
                            response_tx: None,
                        },
                        true,
                    )
                    .await
                }
                _ => {
                    return Err(ExchangeError::InvalidParameter {
                        message: format!("unknown command kind {kind}"),
                    });
                }
            };
            if observed.is_none() {
                log::error!("replay of {command_id} did not reach a terminal state");
                std::process::exit(1);
            }
            let _ = market_id;
        }

        let violations = command::invariant_rows(&self.db).await?;
        if !violations.is_empty() {
            log::error!("ledger invariant failed after recovery: {violations:?}");
            std::process::exit(1);
        }
        self.record_depth().await;
        Ok(())
    }

    async fn record_depth(&self) {
        let books = self.orderbooks.read().await;
        metrics::record_orderbooks(&books);
    }

    fn spawn_snapshot_broadcaster(&self) -> JoinHandle<()> {
        let event_tx = self.event_tx.clone();
        let orderbooks = Arc::clone(&self.orderbooks);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(1000));
            loop {
                interval.tick().await;
                let snapshots = {
                    let books = orderbooks.read().await;
                    metrics::record_orderbooks(&books);
                    books.snapshots()
                };
                for snapshot in snapshots {
                    let _ = event_tx.send(EngineEvent::OrderbookSnapshot {
                        orderbook: snapshot,
                    });
                }
            }
        })
    }
}

fn observe_queue(scheduler: &Scheduler) {
    metrics::set_queue_depth(scheduler.len());
    metrics::set_market_queue_depths(&scheduler.depth_by_market());
}

fn result_name(result: command::Observe) -> &'static str {
    match result {
        command::Observe::Committed => "committed",
        command::Observe::Rejected => "rejected",
    }
}

// Keep the old names referenced by nothing; silence unused imports in case of partial builds.
#[allow(dead_code)]
fn _status(status: OrderStatus, order_type: OrderType) -> (OrderStatus, OrderType) {
    (status, order_type)
}
