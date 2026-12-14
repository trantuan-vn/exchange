pub mod bus;
pub mod command;
pub mod executor;
pub mod fence;
pub mod gates;
pub mod matcher;
pub mod math;
pub mod orderbook;
pub mod pnl;
pub mod queue;
pub mod scheduler;
pub mod seq;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{broadcast, mpsc, Notify, RwLock};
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
use queue::{decide, Decision, QueueLimits};
use scheduler::Scheduler;

static MARKET_TASKS: std::sync::LazyLock<Mutex<HashMap<String, String>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Task id of the worker that last ran a command for `market`.
pub fn market_task_id(market: &str) -> Option<String> {
    MARKET_TASKS.lock().ok()?.get(market).cloned()
}

fn remember_task(market: &str) {
    if market.is_empty() || market == UNSCOPED {
        return;
    }
    let id = format!("{:?}", tokio::task::id());
    if let Ok(mut tasks) = MARKET_TASKS.lock() {
        tasks.insert(market.to_string(), id);
    }
}

const UNSCOPED: &str = "unscoped";

#[derive(Clone)]
pub struct EngineOptions {
    pub limits: QueueLimits,
    /// When set, market tasks wait until the mutex is free before taking the next command.
    pub pause: Option<Arc<tokio::sync::Mutex<()>>>,
    /// Set while this process holds the fence and has finished recovery.
    pub accepting: Arc<AtomicBool>,
    /// Publish fails after commit. The ledger row stays.
    pub fail_bus: bool,
    /// Tests ask the holder to release the fence and leave the command loop.
    pub handoff: Arc<Handoff>,
}

/// A test can request that the live holder stop, then wait until the lease is released.
pub struct Handoff {
    stop: AtomicBool,
    wake: Notify,
    released: Notify,
}

impl Handoff {
    fn new() -> Self {
        Self {
            stop: AtomicBool::new(false),
            wake: Notify::new(),
            released: Notify::new(),
        }
    }

    pub fn request(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    pub async fn released(&self) {
        self.released.notified().await;
    }
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            limits: QueueLimits::from_env(),
            pause: None,
            accepting: Arc::new(AtomicBool::new(false)),
            fail_bus: false,
            handoff: Arc::new(Handoff::new()),
        }
    }
}

pub(crate) struct EngineCore {
    db: Db,
    orderbooks: Arc<RwLock<Orderbooks>>,
    event_tx: broadcast::Sender<EngineEvent>,
    /// Commands popped onto a worker, or waiting to be replayed. A `received`
    /// row for one of these is not a dangling command.
    inflight_commands: Arc<Mutex<HashSet<Uuid>>>,
    fence_epoch: Arc<std::sync::atomic::AtomicI64>,
    fence_lost: Arc<Notify>,
    fail_bus: bool,
    accepting: Arc<AtomicBool>,
}

pub struct MatchingEngine {
    core: Arc<EngineCore>,
    engine_rx: mpsc::Receiver<EngineRequest>,
    options: EngineOptions,
}

struct Lane {
    scheduler: Mutex<Scheduler>,
    notify: Notify,
}

struct Flight {
    count: AtomicUsize,
    idle: Notify,
}

impl Flight {
    fn begin(&self) {
        self.count.fetch_add(1, Ordering::SeqCst);
    }

    fn end(&self) {
        if self.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.idle.notify_waiters();
        }
    }

    async fn wait_idle(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.count.load(Ordering::SeqCst) == 0 {
                return;
            }
            notified.await;
        }
    }
}

struct PopGuard {
    flight: Arc<Flight>,
    inflight: Arc<Mutex<HashMap<Uuid, String>>>,
    commands: Arc<Mutex<HashSet<Uuid>>>,
    order_id: Option<Uuid>,
    command_id: Option<Uuid>,
}

impl Drop for PopGuard {
    fn drop(&mut self) {
        if let Some(order_id) = self.order_id.take() {
            if let Ok(mut inflight) = self.inflight.lock() {
                inflight.remove(&order_id);
            }
        }
        if let Some(command_id) = self.command_id.take() {
            if let Ok(mut commands) = self.commands.lock() {
                commands.remove(&command_id);
            }
        }
        self.flight.end();
    }
}

impl MatchingEngine {
    pub fn new(
        db: Db,
        engine_rx: mpsc::Receiver<EngineRequest>,
        event_tx: broadcast::Sender<EngineEvent>,
    ) -> Self {
        Self::with_options(db, engine_rx, event_tx, EngineOptions::default())
    }

    pub fn with_options(
        db: Db,
        engine_rx: mpsc::Receiver<EngineRequest>,
        event_tx: broadcast::Sender<EngineEvent>,
        options: EngineOptions,
    ) -> Self {
        metrics::install();
        Self {
            core: Arc::new(EngineCore {
                db,
                orderbooks: Arc::new(RwLock::new(Orderbooks::new())),
                event_tx,
                inflight_commands: Arc::new(Mutex::new(HashSet::new())),
                fence_epoch: Arc::new(std::sync::atomic::AtomicI64::new(0)),
                fence_lost: Arc::new(Notify::new()),
                fail_bus: options.fail_bus,
                accepting: Arc::clone(&options.accepting),
            }),
            engine_rx,
            options,
        }
    }

    pub async fn run(mut self) {
        let holder = fence::holder_name();
        let snapshot_handle = self.core.spawn_snapshot_broadcaster();
        loop {
            match fence::try_acquire(
                &self.core.db.postgres,
                &holder,
                Arc::clone(&self.core.fence_epoch),
                Arc::clone(&self.core.fence_lost),
            )
            .await
            {
                Ok(Some(held)) => {
                    self.core.accepting.store(false, Ordering::SeqCst);
                    if let Err(error) = self.core.recover().await {
                        log::error!("engine recovery failed: {error}");
                        std::process::exit(1);
                    }
                    self.core.accepting.store(true, Ordering::SeqCst);
                    let exit = self.command_loop().await;
                    self.core.accepting.store(false, Ordering::SeqCst);
                    held.release().await;
                    if exit == LoopExit::Closed {
                        self.options.handoff.released.notify_one();
                        break;
                    }
                }
                Ok(None) => {
                    self.core.accepting.store(false, Ordering::SeqCst);
                    if let Err(error) = self.core.follow_standby().await {
                        log::error!("standby follow failed: {error}");
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                Err(error) => {
                    log::error!("fence acquire failed: {error}");
                    self.core.accepting.store(false, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
        snapshot_handle.abort();
    }

    async fn command_loop(&mut self) -> LoopExit {
        let lanes: Arc<Mutex<HashMap<String, Arc<Lane>>>> = Arc::new(Mutex::new(HashMap::new()));
        let admit = Arc::new(tokio::sync::Mutex::new(()));
        let flight = Arc::new(Flight {
            count: AtomicUsize::new(0),
            idle: Notify::new(),
        });
        let inflight = Arc::new(Mutex::new(HashMap::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let mut workers: Vec<JoinHandle<()>> = Vec::new();
        let mut house: HashMap<Uuid, bool> = HashMap::new();

        loop {
            if self.core.fence_epoch.load(Ordering::SeqCst) == 0 {
                self.stop_workers(&lanes, &shutdown, &mut workers).await;
                return LoopExit::Lost;
            }
            if self.options.handoff.stop.load(Ordering::SeqCst) {
                self.stop_workers(&lanes, &shutdown, &mut workers).await;
                return LoopExit::Closed;
            }
            let first = tokio::select! {
                biased;
                _ = self.options.handoff.wake.notified() => {
                    if self.options.handoff.stop.load(Ordering::SeqCst) {
                        self.stop_workers(&lanes, &shutdown, &mut workers).await;
                        return LoopExit::Closed;
                    }
                    continue;
                }
                _ = self.core.fence_lost.notified() => {
                    if self.core.fence_epoch.load(Ordering::SeqCst) == 0 {
                        self.stop_workers(&lanes, &shutdown, &mut workers).await;
                        return LoopExit::Lost;
                    }
                    continue;
                }
                msg = self.engine_rx.recv() => match msg {
                    Some(msg) => msg,
                    None => {
                        self.stop_workers(&lanes, &shutdown, &mut workers).await;
                        return LoopExit::Closed;
                    }
                }
            };
            let _gate = admit.lock().await;
            let mut batch = vec![first];
            while let Ok(next) = self.engine_rx.try_recv() {
                batch.push(next);
            }
            for request in batch {
                if let EngineRequest::CancelAll(command) = &request {
                    if command.market_id.is_none() {
                        let EngineRequest::CancelAll(command) = request else {
                            continue;
                        };
                        flight.wait_idle().await;
                        let started = std::time::Instant::now();
                        let observed = self.core.handle_cancel_all(command, false).await;
                        if let Some(result) = observed {
                            metrics::observe_command(
                                "cancel_all",
                                result_name(result),
                                started.elapsed().as_secs_f64(),
                            );
                        }
                        self.core.record_depth().await;
                        continue;
                    }
                }
                let market = match target_market(
                    &request,
                    &lanes,
                    &inflight,
                    &self.core.orderbooks,
                    &self.core.db,
                )
                .await
                {
                    Ok(market) => market,
                    Err(error) => {
                        request.fail(error);
                        continue;
                    }
                };
                let lane = ensure_lane(
                    &lanes,
                    &market,
                    &self.core,
                    &admit,
                    &flight,
                    &inflight,
                    &shutdown,
                    &self.options,
                    &mut workers,
                );
                let place = matches!(request, EngineRequest::Place(_));
                let account_id = request.account_id();
                let house_account = if place {
                    match is_house(&self.core.db, &mut house, account_id).await {
                        Ok(house_account) => house_account,
                        Err(error) => {
                            request.fail(error);
                            continue;
                        }
                    }
                } else {
                    false
                };
                let decision = {
                    let mut scheduler = lane.scheduler.lock().expect("market queue");
                    let decision = decide(
                        place,
                        house_account,
                        scheduler.pending_places(account_id),
                        scheduler.len(),
                        scheduler.predicted_depth(),
                        self.options.limits,
                    );
                    if decision == Decision::Accept {
                        scheduler.push(request);
                        metrics::inc_intake(&market);
                        drop(scheduler);
                        lane.notify.notify_one();
                        continue;
                    }
                    decision
                };
                if matches!(request, EngineRequest::DropResting { .. }) {
                    log::warn!("drop resting refused: {decision:?}");
                }
                match decision {
                    Decision::AccountQueue => metrics::inc_account_queue(),
                    Decision::QueueFull => metrics::inc_queue_full(),
                    Decision::Shed => metrics::inc_shed(),
                    Decision::Accept => {}
                }
                if let Some(error) = decision.error() {
                    request.fail(error);
                }
            }
            publish_depths(&lanes);
        }
    }

    async fn stop_workers(
        &self,
        lanes: &Mutex<HashMap<String, Arc<Lane>>>,
        shutdown: &AtomicBool,
        workers: &mut Vec<JoinHandle<()>>,
    ) {
        shutdown.store(true, Ordering::SeqCst);
        if let Ok(lanes) = lanes.lock() {
            for lane in lanes.values() {
                lane.notify.notify_waiters();
            }
        }
        for worker in workers.drain(..) {
            let _ = worker.await;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopExit {
    Closed,
    Lost,
}

fn ensure_lane(
    lanes: &Arc<Mutex<HashMap<String, Arc<Lane>>>>,
    market: &str,
    core: &Arc<EngineCore>,
    admit: &Arc<tokio::sync::Mutex<()>>,
    flight: &Arc<Flight>,
    inflight: &Arc<Mutex<HashMap<Uuid, String>>>,
    shutdown: &Arc<AtomicBool>,
    options: &EngineOptions,
    workers: &mut Vec<JoinHandle<()>>,
) -> Arc<Lane> {
    let mut guard = lanes.lock().expect("lanes");
    if let Some(lane) = guard.get(market) {
        return Arc::clone(lane);
    }
    let lane = Arc::new(Lane {
        scheduler: Mutex::new(Scheduler::default()),
        notify: Notify::new(),
    });
    guard.insert(market.to_string(), Arc::clone(&lane));
    drop(guard);
    log::info!("market task started for {market}");
    let market = market.to_string();
    let lane_task = Arc::clone(&lane);
    let lanes = Arc::clone(lanes);
    let core = Arc::clone(core);
    let admit = Arc::clone(admit);
    let flight = Arc::clone(flight);
    let inflight = Arc::clone(inflight);
    let shutdown = Arc::clone(shutdown);
    let pause = options.pause.clone();
    workers.push(tokio::spawn(async move {
        market_task(
            market, lane_task, lanes, core, admit, flight, inflight, shutdown, pause,
        )
        .await;
    }));
    lane
}

#[allow(clippy::too_many_arguments)]
async fn market_task(
    market: String,
    lane: Arc<Lane>,
    lanes: Arc<Mutex<HashMap<String, Arc<Lane>>>>,
    core: Arc<EngineCore>,
    admit: Arc<tokio::sync::Mutex<()>>,
    flight: Arc<Flight>,
    inflight: Arc<Mutex<HashMap<Uuid, String>>>,
    shutdown: Arc<AtomicBool>,
    pause: Option<Arc<tokio::sync::Mutex<()>>>,
) {
    loop {
        if let Some(pause) = &pause {
            let _guard = pause.lock().await;
        }
        if shutdown.load(Ordering::SeqCst) {
            break;
        }
        let step = {
            let _gate = admit.lock().await;
            let popped = {
                let mut scheduler = lane.scheduler.lock().expect("market queue");
                scheduler.pop()
            };
            match popped {
                None => None,
                Some(request) => {
                    let order_id = match &request {
                        EngineRequest::Place(command) => Some(command.order_id),
                        _ => None,
                    };
                    if let Some(order_id) = order_id {
                        inflight
                            .lock()
                            .expect("inflight")
                            .insert(order_id, market.clone());
                    }
                    let command_id = request.command_id();
                    if let Some(command_id) = command_id {
                        core.inflight_commands
                            .lock()
                            .expect("inflight commands")
                            .insert(command_id);
                    }
                    flight.begin();
                    Some((request, order_id, command_id))
                }
            }
        };
        let Some((request, order_id, command_id)) = step else {
            lane.notify.notified().await;
            continue;
        };
        let _guard = PopGuard {
            flight: Arc::clone(&flight),
            inflight: Arc::clone(&inflight),
            commands: Arc::clone(&core.inflight_commands),
            order_id,
            command_id,
        };
        remember_task(&market);
        let started = std::time::Instant::now();
        let kind = request.kind();
        let observed = execute(&core, request).await;
        if let Some(result) = observed {
            metrics::observe_command(kind, result_name(result), started.elapsed().as_secs_f64());
        }
        {
            let mut scheduler = lane.scheduler.lock().expect("market queue");
            scheduler.note_finished();
        }
        core.record_depth().await;
        publish_depths(&lanes);
    }
}

async fn execute(core: &EngineCore, request: EngineRequest) -> Option<command::Observe> {
    match request {
        EngineRequest::Place(command) => core.handle_place(command, false).await,
        EngineRequest::Cancel(command) => core.handle_cancel(command, false).await,
        EngineRequest::CancelAll(command) => core.handle_cancel_all(command, false).await,
        EngineRequest::DropResting {
            market_id,
            order_ids,
        } => {
            let mut books = core.orderbooks.write().await;
            let book = books.get_or_create(&market_id);
            for order_id in order_ids {
                book.remove_order(order_id);
            }
            None
        }
    }
}

async fn target_market(
    request: &EngineRequest,
    lanes: &Mutex<HashMap<String, Arc<Lane>>>,
    inflight: &Mutex<HashMap<Uuid, String>>,
    books: &RwLock<Orderbooks>,
    db: &Db,
) -> Result<String, ExchangeError> {
    match request {
        EngineRequest::Place(command) => Ok(command.market_id.clone()),
        EngineRequest::CancelAll(command) => Ok(command
            .market_id
            .clone()
            .unwrap_or_else(|| UNSCOPED.to_string())),
        EngineRequest::DropResting { market_id, .. } => Ok(if market_id.is_empty() {
            UNSCOPED.to_string()
        } else {
            market_id.clone()
        }),
        EngineRequest::Cancel(command) => {
            let order_id = command.order_id;
            if let Ok(lanes) = lanes.lock() {
                for (market, lane) in lanes.iter() {
                    if lane
                        .scheduler
                        .lock()
                        .expect("market queue")
                        .contains_place_order(order_id)
                    {
                        return Ok(market.clone());
                    }
                }
            }
            if let Some(market) = inflight.lock().expect("inflight").get(&order_id) {
                return Ok(market.clone());
            }
            {
                let books = books.read().await;
                if let Some(order) = books.find(order_id) {
                    return Ok(order.market_id);
                }
            }
            if let Some(order) = db.find_order(order_id).await? {
                return Ok(order.market_id);
            }
            Ok(UNSCOPED.to_string())
        }
    }
}

async fn is_house(
    db: &Db,
    cache: &mut HashMap<Uuid, bool>,
    account_id: Uuid,
) -> Result<bool, ExchangeError> {
    if let Some(house) = cache.get(&account_id) {
        return Ok(*house);
    }
    match db.get_account(account_id).await {
        Ok(account) => {
            let house = account.kind == "house";
            cache.insert(account_id, house);
            Ok(house)
        }
        Err(_) => Ok(false),
    }
}

fn publish_depths(lanes: &Mutex<HashMap<String, Arc<Lane>>>) {
    let Ok(lanes) = lanes.lock() else {
        return;
    };
    let mut rows = Vec::new();
    let mut total = 0usize;
    for (market, lane) in lanes.iter() {
        let depth = lane.scheduler.lock().expect("market queue").len();
        total += depth;
        rows.push((market.clone(), depth));
    }
    rows.sort_by(|left, right| left.0.cmp(&right.0));
    metrics::set_queue_depth(total);
    metrics::set_market_queue_depths(&rows);
}

impl EngineCore {
    async fn recover(&self) -> Result<(), ExchangeError> {
        self.load_open_book().await?;
        self.replay_dangling().await?;
        self.check_invariants().await
    }

    /// Standby tracks committed rows and does not replay `received`.
    async fn follow_standby(&self) -> Result<(), ExchangeError> {
        self.load_open_book().await?;
        let mut pointers = seq::max_pointers(&self.db).await?;
        let ok = {
            let mut books = self.orderbooks.write().await;
            seq::apply_after(&self.db, &mut books, &mut pointers).await?
        };
        if !ok {
            self.load_open_book().await?;
        }
        Ok(())
    }

    async fn load_open_book(&self) -> Result<(), ExchangeError> {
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
        *books = Orderbooks::new();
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
        Ok(())
    }

    async fn replay_dangling(&self) -> Result<(), ExchangeError> {
        let dangling = self.db.dangling_received().await?;
        {
            let mut inflight = self.inflight_commands.lock().expect("inflight commands");
            for command in &dangling {
                inflight.insert(command.command_id);
            }
        }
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
            self.inflight_commands
                .lock()
                .expect("inflight commands")
                .remove(&command_id);
            let _ = market_id;
        }
        Ok(())
    }

    async fn check_invariants(&self) -> Result<(), ExchangeError> {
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
                    let event = EngineEvent::OrderbookSnapshot {
                        orderbook: snapshot,
                    };
                    bus::relay(&event, false).await;
                    let _ = event_tx.send(event);
                }
            }
        })
    }
}

fn result_name(result: command::Observe) -> &'static str {
    match result {
        command::Observe::Committed => "committed",
        command::Observe::Rejected => "rejected",
    }
}

#[allow(dead_code)]
fn _status(status: OrderStatus, order_type: OrderType) -> (OrderStatus, OrderType) {
    (status, order_type)
}
