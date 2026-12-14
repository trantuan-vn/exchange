use std::sync::OnceLock;

use prometheus::{
    Gauge, GaugeVec, HistogramOpts, HistogramVec, IntCounter, IntCounterVec, Opts, Registry,
    TextEncoder,
};

use crate::engine::orderbook::Orderbooks;
use crate::models::domain::Side;

struct Instruments {
    match_duration: HistogramVec,
    queue_depth: Gauge,
    best_size: GaugeVec,
    level_count: GaugeVec,
    cum_size: GaugeVec,
    replayed: IntCounter,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let registry = prometheus::default_registry();
        let match_duration = HistogramVec::new(
            HistogramOpts::new(
                "engine_match_duration_seconds",
                "Time from taking an authenticated command until the ledger commit or rejection",
            )
            .buckets(vec![
                0.0001, 0.0005, 0.001, 0.002, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 1.0,
            ]),
            &["command", "result"],
        )
        .expect("match duration histogram");
        let queue_depth = Gauge::with_opts(Opts::new(
            "engine_queue_depth",
            "Authenticated commands accepted into the scheduler and not yet running",
        ))
        .expect("queue depth gauge");
        let best_size = GaugeVec::new(
            Opts::new("orderbook_best_size", "Base size resting at the best price"),
            &["market", "side"],
        )
        .expect("best size gauge");
        let level_count = GaugeVec::new(
            Opts::new("orderbook_level_count", "Number of price levels"),
            &["market", "side"],
        )
        .expect("level count gauge");
        let cum_size = GaugeVec::new(
            Opts::new(
                "orderbook_cum_size",
                "Cumulative base size of the best N price levels",
            ),
            &["market", "side", "levels"],
        )
        .expect("cumulative size gauge");
        let replayed = IntCounter::with_opts(Opts::new(
            "engine_commands_replayed_total",
            "Commands replayed from a dangling received event",
        ))
        .expect("replay counter");

        register(registry, Box::new(match_duration.clone()));
        register(registry, Box::new(queue_depth.clone()));
        register(registry, Box::new(best_size.clone()));
        register(registry, Box::new(level_count.clone()));
        register(registry, Box::new(cum_size.clone()));
        register(registry, Box::new(replayed.clone()));

        Instruments {
            match_duration,
            queue_depth,
            best_size,
            level_count,
            cum_size,
            replayed,
        }
    })
}

fn register(registry: &Registry, collector: Box<dyn prometheus::core::Collector>) {
    if let Err(error) = registry.register(collector) {
        log::debug!("metrics already registered: {error}");
    }
}

pub fn install() {
    let _ = instruments();
    let _ = scale_instruments();
}

pub fn observe_command(command: &str, result: &str, seconds: f64) {
    instruments()
        .match_duration
        .with_label_values(&[command, result])
        .observe(seconds);
}

pub fn set_queue_depth(depth: usize) {
    instruments().queue_depth.set(depth as f64);
}

pub fn set_market_queue_depths(depths: &[(String, usize)]) {
    let gauge = &scale_instruments().market_queue;
    gauge.reset();
    for (market, depth) in depths {
        gauge.with_label_values(&[market]).set(*depth as f64);
    }
}

pub fn inc_intake(market: &str) {
    scale_instruments()
        .intake
        .with_label_values(&[market])
        .inc();
}

pub fn inc_ws_connections() {
    scale_instruments().ws_connections.inc();
}

pub fn dec_ws_connections() {
    scale_instruments().ws_connections.dec();
}

pub fn ws_connections() -> f64 {
    scale_instruments().ws_connections.get()
}

/// True when this pod is at the hard connection cap from scale-policy.
pub fn ws_hard_reached() -> bool {
    let cap: f64 = std::env::var("ws_connections_per_pod")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0);
    let hard: f64 = std::env::var("ws_hard_ratio")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.85);
    cap > 0.0 && ws_connections() >= cap * hard
}

pub fn inc_replayed() {
    instruments().replayed.inc();
}

struct ScaleInstruments {
    market_queue: GaugeVec,
    intake: IntCounterVec,
    ws_connections: Gauge,
    fence_epoch: Gauge,
    bus_errors: IntCounter,
    queue_full: IntCounter,
    shed: IntCounter,
    account_queue: IntCounter,
    outcome_unknown: IntCounter,
}

fn scale_instruments() -> &'static ScaleInstruments {
    static INSTRUMENTS: OnceLock<ScaleInstruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let registry = prometheus::default_registry();
        let market_queue = GaugeVec::new(
            Opts::new(
                "engine_market_queue_depth",
                "Commands waiting in the scheduler for one market",
            ),
            &["market"],
        )
        .expect("market queue gauge");
        let intake = IntCounterVec::new(
            Opts::new(
                "engine_commands_accepted_total",
                "Commands accepted into the scheduler, for the 30 second forecast",
            ),
            &["market"],
        )
        .expect("intake counter");
        let ws_connections = Gauge::with_opts(Opts::new(
            "edge_ws_connections",
            "Open WebSocket connections on this process",
        ))
        .expect("ws connection gauge");
        let fence_epoch = Gauge::with_opts(Opts::new(
            "sequencer_fence_epoch",
            "Fence epoch held by this process, 0 until a holder exists",
        ))
        .expect("fence epoch gauge");
        let replica_lag = Gauge::with_opts(Opts::new(
            "postgres_replica_lag_seconds",
            "Replica lag observed by this process",
        ))
        .expect("replica lag gauge");
        let bus_errors = IntCounter::with_opts(Opts::new(
            "engine_bus_publish_errors_total",
            "Post-commit bus publish failures",
        ))
        .expect("bus error counter");
        let queue_full = IntCounter::with_opts(Opts::new(
            "engine_queue_full_total",
            "Commands refused because the market queue was full",
        ))
        .expect("queue full counter");
        let shed = IntCounter::with_opts(Opts::new(
            "engine_shed_total",
            "New places refused because the market queue was predicted full",
        ))
        .expect("shed counter");
        let account_queue = IntCounter::with_opts(Opts::new(
            "engine_account_queue_total",
            "Places refused because one account filled its own queue",
        ))
        .expect("account queue counter");
        let outcome_unknown = IntCounter::with_opts(Opts::new(
            "engine_outcome_unknown_total",
            "Trade calls that ended without a stored outcome",
        ))
        .expect("outcome unknown counter");
        register(registry, Box::new(market_queue.clone()));
        register(registry, Box::new(intake.clone()));
        register(registry, Box::new(ws_connections.clone()));
        fence_epoch.set(0.0);
        replica_lag.set(0.0);
        ws_connections.set(0.0);
        register(registry, Box::new(fence_epoch.clone()));
        register(registry, Box::new(replica_lag));
        register(registry, Box::new(bus_errors.clone()));
        register(registry, Box::new(queue_full.clone()));
        register(registry, Box::new(shed.clone()));
        register(registry, Box::new(account_queue.clone()));
        register(registry, Box::new(outcome_unknown.clone()));
        ScaleInstruments {
            market_queue,
            intake,
            ws_connections,
            fence_epoch,
            bus_errors,
            queue_full,
            shed,
            account_queue,
            outcome_unknown,
        }
    })
}

pub fn set_fence_epoch(epoch: i64) {
    scale_instruments().fence_epoch.set(epoch as f64);
}

pub fn inc_bus_publish_error() {
    scale_instruments().bus_errors.inc();
}

pub fn inc_outcome_unknown() {
    scale_instruments().outcome_unknown.inc();
}

pub fn inc_queue_full() {
    scale_instruments().queue_full.inc();
}

pub fn inc_shed() {
    scale_instruments().shed.inc();
}

pub fn inc_account_queue() {
    scale_instruments().account_queue.inc();
}

pub fn record_orderbooks(books: &Orderbooks) {
    let metrics = instruments();
    for (market_id, book) in books.iter() {
        record_side(metrics, market_id, "buy", &book.sizes_best_first(Side::Buy));
        record_side(
            metrics,
            market_id,
            "sell",
            &book.sizes_best_first(Side::Sell),
        );
    }
}

fn record_side(metrics: &Instruments, market: &str, side: &str, sizes: &[u128]) {
    let best = sizes.first().copied().unwrap_or(0);
    metrics
        .best_size
        .with_label_values(&[market, side])
        .set(best as f64);
    metrics
        .level_count
        .with_label_values(&[market, side])
        .set(sizes.len() as f64);
    for (label, n) in [("1", 1usize), ("5", 5), ("10", 10)] {
        let cum: u128 = sizes.iter().take(n).sum();
        metrics
            .cum_size
            .with_label_values(&[market, side, label])
            .set(cum as f64);
    }
}

fn ops_gauges() -> &'static (GaugeVec, GaugeVec) {
    static GAUGES: OnceLock<(GaugeVec, GaugeVec)> = OnceLock::new();
    GAUGES.get_or_init(|| {
        let open = GaugeVec::new(
            Opts::new("surveillance_open", "Open surveillance alerts by rule"),
            &["rule"],
        )
        .expect("surveillance gauge");
        let due = GaugeVec::new(
            Opts::new(
                "incident_disclosure_due_seconds",
                "Seconds until the 24 hour disclosure deadline",
            ),
            &["incident_id"],
        )
        .expect("disclosure gauge");
        let registry = prometheus::default_registry();
        register(registry, Box::new(open.clone()));
        register(registry, Box::new(due.clone()));
        (open, due)
    })
}

pub fn set_ops_gauges(open: &[(String, i64)], due: &[(String, f64)]) {
    let (open_gauge, due_gauge) = ops_gauges();
    open_gauge.reset();
    due_gauge.reset();
    for (rule, count) in open {
        open_gauge.with_label_values(&[rule]).set(*count as f64);
    }
    for (incident_id, seconds) in due {
        due_gauge.with_label_values(&[incident_id]).set(*seconds);
    }
}

pub fn encode() -> String {
    let _ = instruments();
    let metric_families = prometheus::gather();
    let mut buffer = String::new();
    TextEncoder::new()
        .encode_utf8(&metric_families, &mut buffer)
        .expect("prometheus text encoding");
    buffer
}

pub async fn serve(addr: &str) -> anyhow::Result<()> {
    use axum::{routing::get, Router};
    install();
    let app = Router::new().route("/metrics", get(|| async { encode() }));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    log::info!("metrics listening on {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

struct CustodyInstruments {
    chain_gap: GaugeVec,
    claim_gap: GaugeVec,
    withdrawals: GaugeVec,
    source_tip: GaugeVec,
    fiat_unmatched: Gauge,
}

/// Gauges written after each reconciliation by `custodyd` and `fiatd`. No `account_id` label.
fn custody_instruments() -> &'static CustodyInstruments {
    static INSTRUMENTS: OnceLock<CustodyInstruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let registry = prometheus::default_registry();
        let chain_gap = GaugeVec::new(
            Opts::new(
                "custody_chain_gap_atoms",
                "chain_balance minus client_custody at the final depth",
            ),
            &["token"],
        )
        .expect("chain gap gauge");
        let claim_gap = GaugeVec::new(
            Opts::new(
                "custody_claim_gap_atoms",
                "Client claims minus client_custody",
            ),
            &["token"],
        )
        .expect("claim gap gauge");
        let withdrawals = GaugeVec::new(
            Opts::new("custody_withdrawals", "Withdrawal requests by status"),
            &["token", "status"],
        )
        .expect("withdrawals gauge");
        let source_tip = GaugeVec::new(
            Opts::new(
                "custody_source_tip_height",
                "Tip height reported by each block source",
            ),
            &["token", "source"],
        )
        .expect("source tip gauge");
        let fiat_unmatched = Gauge::with_opts(Opts::new(
            "fiat_unmatched_count",
            "Statement lines left unmatched in suspense",
        ))
        .expect("fiat unmatched gauge");
        register(registry, Box::new(chain_gap.clone()));
        register(registry, Box::new(claim_gap.clone()));
        register(registry, Box::new(withdrawals.clone()));
        register(registry, Box::new(source_tip.clone()));
        register(registry, Box::new(fiat_unmatched.clone()));
        CustodyInstruments {
            chain_gap,
            claim_gap,
            withdrawals,
            source_tip,
            fiat_unmatched,
        }
    })
}

pub fn set_custody_gaps(token: &str, chain_gap: i128, claim_gap: i128) {
    let metrics = custody_instruments();
    metrics
        .chain_gap
        .with_label_values(&[token])
        .set(chain_gap as f64);
    metrics
        .claim_gap
        .with_label_values(&[token])
        .set(claim_gap as f64);
}

pub fn set_custody_withdrawals(token: &str, status: &str, count: i64) {
    custody_instruments()
        .withdrawals
        .with_label_values(&[token, status])
        .set(count as f64);
}

pub fn set_source_tip(token: &str, source: &str, height: i64) {
    custody_instruments()
        .source_tip
        .with_label_values(&[token, source])
        .set(height as f64);
}

pub fn set_fiat_unmatched(count: i64) {
    custody_instruments().fiat_unmatched.set(count as f64);
}

struct PilotInstruments {
    daily_close_clean: Gauge,
    filing_overdue: Gauge,
    house_halted: Gauge,
    pool_owed: GaugeVec,
}

fn pilot_instruments() -> &'static PilotInstruments {
    static INSTRUMENTS: OnceLock<PilotInstruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let registry = prometheus::default_registry();
        let daily_close_clean = Gauge::with_opts(Opts::new(
            "daily_close_clean",
            "1 when the latest daily close is clean for every book",
        ))
        .expect("daily close gauge");
        let filing_overdue = Gauge::with_opts(Opts::new(
            "regulatory_filing_overdue",
            "1 when a past pilot month has no on-time filing",
        ))
        .expect("filing gauge");
        let house_halted = Gauge::with_opts(Opts::new(
            "house_trading_halted",
            "1 when the house book is halted",
        ))
        .expect("house halt gauge");
        let pool_owed = GaugeVec::new(
            Opts::new(
                "pool_owed",
                "Signed atoms the client pool owes the house pool",
            ),
            &["token"],
        )
        .expect("pool gauge");
        register(registry, Box::new(daily_close_clean.clone()));
        register(registry, Box::new(filing_overdue.clone()));
        register(registry, Box::new(house_halted.clone()));
        register(registry, Box::new(pool_owed.clone()));
        PilotInstruments {
            daily_close_clean,
            filing_overdue,
            house_halted,
            pool_owed,
        }
    })
}

pub fn set_daily_close(clean: bool) {
    pilot_instruments()
        .daily_close_clean
        .set(if clean { 1.0 } else { 0.0 });
}

pub fn set_filing_overdue(overdue: bool) {
    pilot_instruments()
        .filing_overdue
        .set(if overdue { 1.0 } else { 0.0 });
}

pub fn set_house_halted(halted: bool) {
    pilot_instruments()
        .house_halted
        .set(if halted { 1.0 } else { 0.0 });
}

struct BookMetrics {
    mismatch: IntCounter,
    residency_ok: Gauge,
}

fn book_metrics() -> &'static BookMetrics {
    static METRICS: OnceLock<BookMetrics> = OnceLock::new();
    METRICS.get_or_init(|| {
        let registry = prometheus::default_registry();
        let mismatch = IntCounter::with_opts(Opts::new(
            "venue_mismatch_total",
            "Requests whose book id did not match this process",
        ))
        .expect("venue mismatch counter");
        let residency_ok = Gauge::with_opts(Opts::new(
            "residency_ok",
            "1 after reject_residency has passed",
        ))
        .expect("residency gauge");
        register(registry, Box::new(mismatch.clone()));
        register(registry, Box::new(residency_ok.clone()));
        BookMetrics {
            mismatch,
            residency_ok,
        }
    })
}

pub fn inc_venue_mismatch() {
    book_metrics().mismatch.inc();
}

pub fn set_residency_ok() {
    book_metrics().residency_ok.set(1.0);
}

pub fn set_pool_owed(token: &str, owed: i128) {
    pilot_instruments()
        .pool_owed
        .with_label_values(&[token])
        .set(owed as f64);
}
