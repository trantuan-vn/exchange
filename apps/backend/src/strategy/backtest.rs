//! Candle backtest for a grid or DCA config. Nothing here writes `user_bots`.
//!
//! A decision at candle `t` uses only bars that already closed. The bar's own high and low are
//! used afterwards, and only to see whether a resting limit fills. A buy fills when `low < P`
//! and a sell when `high > P`. The fill price is `P`.
//!
//! Fees use the same `floor(amount * bps / 10000)` path as the engine. Slippage is not a fee:
//! it reduces base received on a buy and quote received on a sell, because the book depth was
//! not stored.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Mutex, OnceLock};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::ledger::money::{fill_amounts, quote_amount, FillRates};
use crate::models::domain::Side;
use crate::strategy::{dca, grid};
use crate::venue;

pub const DISCLAIMER: &str = "Kết quả backtest không bảo đảm kết quả tương lai. Hiệu suất trên dữ liệu quá khứ không phản ánh lợi nhuận thật.";

/// More candles than this and the route returns 202 while the strategy task finishes the run.
pub const SYNC_CANDLE_LIMIT: i64 = 50_000;

const MAX_SPAN_SECONDS: i64 = 366 * 24 * 60 * 60;
const SLIPPAGE_DEFAULT: u32 = 10;
const SLIPPAGE_MAX: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BacktestWindow {
    pub trade_count: String,
    pub fees_quote: String,
    pub net_quote: String,
    pub max_drawdown_quote: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BacktestResult {
    pub in_sample: BacktestWindow,
    pub out_of_sample: BacktestWindow,
    pub disclaimer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BacktestAccepted {
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BacktestRecord {
    pub id: Uuid,
    pub status: String,
    pub result: Option<BacktestResult>,
    pub error_code: Option<String>,
}

pub enum Outcome {
    Ready(BacktestResult),
    Accepted(Uuid),
}

#[derive(Clone, Debug)]
struct Bar {
    time: i64,
    high: u128,
    low: u128,
    close: u128,
}

#[derive(Clone, Debug)]
struct FeeSpan {
    effective_at: i64,
    maker_fee_bps: i32,
    vat_bps: i32,
    market_specific: bool,
}

struct SimInput {
    kind: String,
    config: Value,
    from: i64,
    to: i64,
    oos_from: i64,
    slippage_bps: u32,
    tick: u128,
    lot: u128,
    min_size: u128,
    base_decimals: u8,
    maker_fee_bps: i32,
    vat_bps: i32,
    candles: Vec<Bar>,
    fees: Vec<FeeSpan>,
    require_schedule: bool,
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Debug)]
struct SimFill {
    time: i64,
    side: Side,
    price: u128,
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug)]
struct Simulation {
    result: BacktestResult,
    in_fills: Vec<SimFill>,
    out_fills: Vec<SimFill>,
}

struct Request {
    kind: String,
    market_id: String,
    config: Value,
    from: i64,
    to: i64,
    oos_from: i64,
    slippage_bps: u32,
}

impl Request {
    fn stored(&self) -> Value {
        json!({
            "kind": self.kind,
            "market_id": self.market_id,
            "config": self.config,
            "from": self.from,
            "to": self.to,
            "oos_from": self.oos_from,
            "slippage_bps": self.slippage_bps,
        })
    }
}

/// Bearer or a read key. A short range returns the result. A long range returns an id.
pub async fn submit(db: &Db, account_id: Uuid, body: &Value) -> Result<Outcome> {
    let request = parse_request(body)?;
    let market = load_market(db, &request.market_id).await?;
    let _ = db.get_token(&market.base_ticker).await?;
    let stored = request.stored();
    let step = step_seconds(&request.kind)?;
    if estimate_candles(step, request.from, request.to) > SYNC_CANDLE_LIMIT {
        let id = Uuid::new_v4();
        db.insert_backtest(id, account_id, &stored, "running", None, None)
            .await?;
        drive(db.clone());
        return Ok(Outcome::Accepted(id));
    }
    let result = execute(db, &stored).await?;
    let id = Uuid::new_v4();
    let payload = serde_json::to_value(&result).map_err(|_| invalid("backtest result"))?;
    db.insert_backtest(id, account_id, &stored, "done", Some(&payload), None)
        .await?;
    Ok(Outcome::Ready(result))
}

pub async fn load(db: &Db, account_id: Uuid, id: Uuid) -> Result<BacktestRecord> {
    let row = db.backtest_for_account(id, account_id).await?;
    let result = match row.result {
        Some(value) => {
            Some(serde_json::from_value(value).map_err(|_| invalid("stored backtest result"))?)
        }
        None => None,
    };
    Ok(BacktestRecord {
        id: row.id,
        status: row.status,
        result,
        error_code: row.error_code,
    })
}

/// Picks up rows left `running`, including after a restart. Safe to call often.
pub fn drive(db: Db) {
    tokio::spawn(async move {
        let ids = match db.list_running_backtests(2).await {
            Ok(ids) => ids,
            Err(error) => {
                log::error!("backtest poll failed: {error}");
                return;
            }
        };
        for id in ids {
            if !claim(id) {
                continue;
            }
            let db = db.clone();
            tokio::spawn(async move {
                if let Err(error) = finish_job(&db, id).await {
                    log::error!("backtest {id} was not recorded: {error}");
                }
                release(id);
            });
        }
    });
}

async fn finish_job(db: &Db, id: Uuid) -> Result<()> {
    let Some(row) = db.backtest(id).await? else {
        return Ok(());
    };
    if row.status != "running" {
        return Ok(());
    }
    match execute(db, &row.request).await {
        Ok(result) => {
            let payload = serde_json::to_value(&result).map_err(|_| invalid("backtest result"))?;
            db.complete_backtest(id, "done", Some(&payload), None).await
        }
        Err(error) => {
            let code = error.error_code();
            db.complete_backtest(id, "failed", None, Some(code.as_str()))
                .await
        }
    }
}

async fn execute(db: &Db, request: &Value) -> Result<BacktestResult> {
    let request = parse_request(request)?;
    let market = load_market(db, &request.market_id).await?;
    let base = db.get_token(&market.base_ticker).await?;
    let step = step_seconds(&request.kind)?;
    let warmup = first_open(request.from, step) - step;
    if warmup < 0 {
        return Err(invalid("no candle before from"));
    }
    let start = unix_time(warmup)?;
    let end = unix_time(request.to)?;
    let interval = if request.kind == "grid" { "1m" } else { "1h" };
    let candles = db.get_candles(&market.id, interval, start, end).await?;
    let bars = candles
        .into_iter()
        .map(|candle| Bar {
            time: candle.timestamp.timestamp(),
            high: candle.high,
            low: candle.low,
            close: candle.close,
        })
        .collect();
    let schedules = db
        .fee_schedules_until(&market.venue_id, &market.id, end)
        .await?;
    let fees = schedules
        .into_iter()
        .map(|row| FeeSpan {
            effective_at: row.effective_at.timestamp(),
            maker_fee_bps: row.maker_fee_bps,
            vat_bps: row.vat_bps,
            market_specific: row.market_id.is_some(),
        })
        .collect();
    let input = SimInput {
        kind: request.kind,
        config: request.config,
        from: request.from,
        to: request.to,
        oos_from: request.oos_from,
        slippage_bps: request.slippage_bps,
        tick: market.tick_size,
        lot: market.lot_size,
        min_size: market.min_size,
        base_decimals: base.decimals,
        maker_fee_bps: market.maker_fee_bps,
        vat_bps: 0,
        candles: bars,
        fees,
        require_schedule: venue::is_vn(),
    };
    let simulation = tokio::task::spawn_blocking(move || simulate(input))
        .await
        .map_err(|_| invalid("backtest worker stopped"))??;
    Ok(simulation.result)
}

async fn load_market(db: &Db, market_id: &str) -> Result<crate::models::domain::Market> {
    let market = db.get_market(market_id).await?;
    if market.venue_id != venue::id() {
        return Err(ExchangeError::MarketNotFound {
            market_id: market_id.to_string(),
        });
    }
    Ok(market)
}

fn simulate(input: SimInput) -> Result<Simulation> {
    let step = step_seconds(&input.kind)?;
    let (sample, oos) = split_candles(&input.candles, input.from, input.oos_from, input.to, step)?;
    ensure_fees(&input, &sample)?;
    ensure_fees(&input, &oos)?;
    let (in_window, in_fills) = run_window(&input, &sample)?;
    let (out_window, out_fills) = run_window(&input, &oos)?;
    Ok(Simulation {
        result: BacktestResult {
            in_sample: in_window,
            out_of_sample: out_window,
            disclaimer: DISCLAIMER.to_string(),
        },
        in_fills,
        out_fills,
    })
}

fn run_window(input: &SimInput, bars: &[Bar]) -> Result<(BacktestWindow, Vec<SimFill>)> {
    let ledger = match input.kind.as_str() {
        "grid" => run_grid(input, bars)?,
        "dca" => run_dca(input, bars)?,
        _ => return Err(invalid("kind must be grid or dca")),
    };
    Ok(ledger.finish())
}

fn run_grid(input: &SimInput, bars: &[Bar]) -> Result<Ledger> {
    let config = grid::parse_config(&input.config)?;
    let reference = bars
        .first()
        .ok_or_else(|| invalid("no candle before from"))?
        .close;
    let planned = grid::plan(
        &config,
        input.tick,
        input.lot,
        input.min_size,
        input.base_decimals,
        reference,
    )?;
    let mut levels = Vec::with_capacity(planned.prices.len());
    for (index, price) in planned.prices.iter().copied().enumerate() {
        let planned_size = planned
            .buys
            .iter()
            .find(|buy| buy.index == index)
            .map(|buy| buy.size)
            .unwrap_or(0);
        levels.push(Level {
            price,
            buy_status: if planned_size > 0 {
                LevelStatus::Open
            } else {
                LevelStatus::Idle
            },
            sell_status: LevelStatus::Idle,
            buy_size: planned_size,
            planned_size,
            pending_base: 0,
            sell_size: 0,
            sell_origin: None,
        });
    }
    let mut ledger = Ledger::default();
    for index in 1..bars.len() {
        let bar = &bars[index];
        let rates = rates_at(input, bar.time)?;
        on_grid_candle(
            &mut levels,
            &mut ledger,
            bar,
            input.base_decimals,
            input.slippage_bps,
            rates,
        )?;
    }
    Ok(ledger)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LevelStatus {
    Idle,
    Open,
    Filled,
}

struct Level {
    price: u128,
    buy_status: LevelStatus,
    sell_status: LevelStatus,
    buy_size: u128,
    planned_size: u128,
    pending_base: u128,
    sell_size: u128,
    sell_origin: Option<usize>,
}

fn on_grid_candle(
    levels: &mut [Level],
    ledger: &mut Ledger,
    bar: &Bar,
    decimals: u8,
    slippage: u32,
    rates: (i32, i32),
) -> Result<()> {
    let mut recycles = Vec::new();
    for index in 0..levels.len() {
        if levels[index].buy_status == LevelStatus::Open && bar.low < levels[index].price {
            let price = levels[index].price;
            let size = levels[index].buy_size;
            let fill = buy_fill(price, size, decimals, slippage, rates)?;
            ledger.note_buy(bar.time, price, &fill)?;
            levels[index].buy_status = LevelStatus::Filled;
            levels[index].pending_base = fill.base_received;
        }
        if levels[index].sell_status == LevelStatus::Open && bar.high > levels[index].price {
            let price = levels[index].price;
            let size = levels[index].sell_size;
            let fill = sell_fill(price, size, decimals, slippage, rates)?;
            ledger.note_sell(bar.time, price, size, &fill)?;
            levels[index].sell_status = LevelStatus::Idle;
            levels[index].sell_size = 0;
            if let Some(origin) = levels[index].sell_origin.take() {
                recycles.push(origin);
            }
        }
    }
    for origin in recycles {
        let planned = levels[origin].planned_size;
        if planned == 0 {
            continue;
        }
        levels[origin].buy_status = LevelStatus::Open;
        levels[origin].buy_size = planned;
        levels[origin].pending_base = 0;
    }
    stage_sells(levels, ledger.base_bought, ledger.base_sold);
    ledger.mark(bar.close, decimals)
}

/// New sells rest for the next candle. This function does not read the current bar.
fn stage_sells(levels: &mut [Level], base_bought: u128, base_sold: u128) {
    let last = levels.len().saturating_sub(1);
    for index in 0..last {
        if levels[index].buy_status != LevelStatus::Filled || levels[index].pending_base == 0 {
            continue;
        }
        if levels[index + 1].sell_status != LevelStatus::Idle {
            continue;
        }
        let increment = levels[index].pending_base;
        let Some(size) = grid::sell_quantity(base_bought, base_sold, increment) else {
            continue;
        };
        levels[index + 1].sell_status = LevelStatus::Open;
        levels[index + 1].sell_size = size;
        levels[index + 1].sell_origin = Some(index);
        levels[index].pending_base = 0;
    }
}

fn run_dca(input: &SimInput, bars: &[Bar]) -> Result<Ledger> {
    let config = dca::parse_config(&input.config)?;
    let reference = bars
        .first()
        .ok_or_else(|| invalid("no candle before from"))?
        .close;
    let _ = dca::plan(
        &config,
        input.tick,
        input.lot,
        input.min_size,
        input.base_decimals,
        reference,
    )?;
    let slice_count = i64::try_from(config.max_quote_total / config.quote_per_slice)
        .map_err(|_| invalid("too many slices"))?;
    let start = bars.get(1).map(|bar| bar.time).unwrap_or(i64::MAX);
    let end = input_window_end(bars);
    let mut ledger = Ledger::default();
    let mut quote_spent = 0u128;
    let mut next_slice = 0i64;
    let mut live: Option<DcaOrder> = None;
    for index in 1..bars.len() {
        let bar = &bars[index];
        let prior_close = bars[index - 1].close;
        let rates = rates_at(input, bar.time)?;
        if let Some(order) = live.take() {
            if bar.time >= order.expire {
                // The next slice has started. This bar does not fill the old order.
            } else if bar.low < order.price {
                let fill = buy_fill(
                    order.price,
                    order.size,
                    input.base_decimals,
                    input.slippage_bps,
                    rates,
                )?;
                ledger.note_buy(bar.time, order.price, &fill)?;
                quote_spent = quote_spent.saturating_add(fill.pay);
            } else {
                live = Some(order);
            }
        }
        while next_slice < slice_count && live.is_none() {
            let due = start + next_slice * config.interval_seconds;
            if due >= end {
                next_slice = slice_count;
                break;
            }
            let expire = due + config.interval_seconds;
            if bar.time < due {
                break;
            }
            if bar.time >= expire.min(end) {
                next_slice += 1;
                continue;
            }
            if quote_spent + config.quote_per_slice > config.max_quote_total {
                next_slice = slice_count;
                break;
            }
            let price = dca::place_price(prior_close, config.ceiling_price);
            let size = grid::limit_size(config.quote_per_slice, price, input.base_decimals)?;
            next_slice += 1;
            if price == 0 || size < input.min_size || size % input.lot != 0 {
                continue;
            }
            if bar.low < price {
                let fill = buy_fill(price, size, input.base_decimals, input.slippage_bps, rates)?;
                ledger.note_buy(bar.time, price, &fill)?;
                quote_spent = quote_spent.saturating_add(fill.pay);
            } else {
                live = Some(DcaOrder {
                    price,
                    size,
                    expire: expire.min(end),
                });
            }
        }
        ledger.mark(bar.close, input.base_decimals)?;
    }
    Ok(ledger)
}

struct DcaOrder {
    price: u128,
    size: u128,
    expire: i64,
}

fn input_window_end(bars: &[Bar]) -> i64 {
    bars.last()
        .map(|bar| bar.time.saturating_add(1))
        .unwrap_or(0)
}

struct BuyFill {
    pay: u128,
    base_received: u128,
    fee_quote: u128,
}

struct SellFill {
    quote_received: u128,
    fee_quote: u128,
}

fn buy_fill(
    price: u128,
    size: u128,
    decimals: u8,
    slippage_bps: u32,
    rates: (i32, i32),
) -> Result<BuyFill> {
    let amounts = fill_amounts(price, size, decimals, maker_rates(rates))?;
    let slip = bps_floor(size, slippage_bps)?;
    let base_received = amounts.buyer_receives.saturating_sub(slip);
    let fee_atoms = amounts
        .buyer_fee
        .checked_add(amounts.buyer_vat)
        .ok_or_else(|| invalid("fee overflow"))?;
    Ok(BuyFill {
        pay: amounts.pay,
        base_received,
        fee_quote: quote_amount(price, fee_atoms, decimals)?,
    })
}

fn sell_fill(
    price: u128,
    size: u128,
    decimals: u8,
    slippage_bps: u32,
    rates: (i32, i32),
) -> Result<SellFill> {
    let amounts = fill_amounts(price, size, decimals, maker_rates(rates))?;
    let slip = bps_floor(amounts.pay, slippage_bps)?;
    let fee_quote = amounts
        .seller_fee
        .checked_add(amounts.seller_vat)
        .ok_or_else(|| invalid("fee overflow"))?;
    Ok(SellFill {
        quote_received: amounts.seller_net.saturating_sub(slip),
        fee_quote,
    })
}

fn maker_rates(rates: (i32, i32)) -> FillRates {
    FillRates {
        buyer_fee_bps: rates.0,
        seller_fee_bps: rates.0,
        vat_bps: rates.1,
        withholding: None,
    }
}

fn bps_floor(amount: u128, bps: u32) -> Result<u128> {
    Ok(amount
        .checked_mul(u128::from(bps))
        .ok_or_else(|| invalid("slippage overflow"))?
        / 10_000)
}

#[derive(Default)]
struct Ledger {
    cash: i128,
    base_bought: u128,
    base_sold: u128,
    fees_quote: u128,
    trade_count: u64,
    peak: i128,
    max_drawdown: i128,
    equity: i128,
    fills: Vec<SimFill>,
}

impl Ledger {
    fn note_buy(&mut self, time: i64, price: u128, fill: &BuyFill) -> Result<()> {
        self.cash = self
            .cash
            .checked_sub(as_i128(fill.pay)?)
            .ok_or_else(|| invalid("quote underflow"))?;
        self.base_bought = self
            .base_bought
            .checked_add(fill.base_received)
            .ok_or_else(|| invalid("base overflow"))?;
        self.fees_quote = self
            .fees_quote
            .checked_add(fill.fee_quote)
            .ok_or_else(|| invalid("fee overflow"))?;
        self.trade_count += 1;
        self.fills.push(SimFill {
            time,
            side: Side::Buy,
            price,
        });
        Ok(())
    }

    fn note_sell(&mut self, time: i64, price: u128, size: u128, fill: &SellFill) -> Result<()> {
        self.cash = self
            .cash
            .checked_add(as_i128(fill.quote_received)?)
            .ok_or_else(|| invalid("quote overflow"))?;
        self.base_sold = self
            .base_sold
            .checked_add(size)
            .ok_or_else(|| invalid("base overflow"))?;
        self.fees_quote = self
            .fees_quote
            .checked_add(fill.fee_quote)
            .ok_or_else(|| invalid("fee overflow"))?;
        self.trade_count += 1;
        self.fills.push(SimFill {
            time,
            side: Side::Sell,
            price,
        });
        Ok(())
    }

    /// Mark inventory at this close. The close is a valuation, not a place decision.
    fn mark(&mut self, close: u128, decimals: u8) -> Result<()> {
        let inventory = self
            .base_bought
            .checked_sub(self.base_sold)
            .ok_or_else(|| invalid("sold more base than the bot bought"))?;
        let marked = quote_amount(close, inventory, decimals)?;
        self.equity = self
            .cash
            .checked_add(as_i128(marked)?)
            .ok_or_else(|| invalid("equity overflow"))?;
        if self.equity > self.peak {
            self.peak = self.equity;
        }
        let drop = self.peak - self.equity;
        if drop > self.max_drawdown {
            self.max_drawdown = drop;
        }
        Ok(())
    }

    fn finish(self) -> (BacktestWindow, Vec<SimFill>) {
        (
            BacktestWindow {
                trade_count: self.trade_count.to_string(),
                fees_quote: self.fees_quote.to_string(),
                net_quote: self.equity.to_string(),
                max_drawdown_quote: self.max_drawdown.to_string(),
            },
            self.fills,
        )
    }
}

fn as_i128(value: u128) -> Result<i128> {
    i128::try_from(value).map_err(|_| invalid("amount exceeds i128"))
}

fn rates_at(input: &SimInput, at: i64) -> Result<(i32, i32)> {
    let mut market: Option<&FeeSpan> = None;
    let mut venue_wide: Option<&FeeSpan> = None;
    for fee in &input.fees {
        if fee.effective_at > at {
            continue;
        }
        let slot = if fee.market_specific {
            &mut market
        } else {
            &mut venue_wide
        };
        if slot
            .map(|best| fee.effective_at >= best.effective_at)
            .unwrap_or(true)
        {
            *slot = Some(fee);
        }
    }
    if let Some(fee) = market.or(venue_wide) {
        return Ok((fee.maker_fee_bps, fee.vat_bps));
    }
    if input.require_schedule {
        return Err(ExchangeError::FeeScheduleMissing);
    }
    Ok((input.maker_fee_bps, input.vat_bps))
}

fn ensure_fees(input: &SimInput, bars: &[Bar]) -> Result<()> {
    if !input.require_schedule {
        return Ok(());
    }
    for bar in bars.iter().skip(1) {
        rates_at(input, bar.time)?;
    }
    Ok(())
}

fn split_candles(
    candles: &[Bar],
    from: i64,
    oos_from: i64,
    to: i64,
    step: i64,
) -> Result<(Vec<Bar>, Vec<Bar>)> {
    let warmup = first_open(from, step) - step;
    if warmup < 0 {
        return Err(invalid("no candle before from"));
    }
    let mut map = BTreeMap::new();
    for candle in candles {
        if candle.time >= 0 && candle.time % step == 0 {
            map.insert(candle.time, candle.clone());
        }
    }
    if !map.contains_key(&warmup) {
        return Err(invalid("no candle before from"));
    }
    let oos_warmup = first_open(oos_from, step) - step;
    if oos_warmup < 0 || !map.contains_key(&oos_warmup) {
        return Err(invalid("no candle before oos_from"));
    }
    let last = last_open_before(to, step);
    if last < warmup {
        return Err(invalid("range does not cover a candle"));
    }
    let mut time = warmup;
    while time <= last {
        if !map.contains_key(&time) {
            return Err(ExchangeError::CandlesGap);
        }
        time += step;
    }
    Ok((
        window(&map, from, oos_from, step)?,
        window(&map, oos_from, to, step)?,
    ))
}

fn window(map: &BTreeMap<i64, Bar>, start: i64, end: i64, step: i64) -> Result<Vec<Bar>> {
    let warmup = first_open(start, step) - step;
    let prior = map
        .get(&warmup)
        .cloned()
        .ok_or_else(|| invalid("no candle before the window"))?;
    let mut bars = vec![prior];
    let first = first_open(start, step);
    let last = last_open_before(end, step);
    if first <= last {
        let mut time = first;
        while time <= last {
            let bar = map.get(&time).cloned().ok_or(ExchangeError::CandlesGap)?;
            bars.push(bar);
            time += step;
        }
    }
    Ok(bars)
}

fn first_open(start: i64, step: i64) -> i64 {
    let remainder = start.rem_euclid(step);
    if remainder == 0 {
        start
    } else {
        start + (step - remainder)
    }
}

fn last_open_before(end: i64, step: i64) -> i64 {
    let remainder = end.rem_euclid(step);
    if remainder == 0 {
        end - step
    } else {
        end - remainder
    }
}

fn step_seconds(kind: &str) -> Result<i64> {
    match kind {
        "grid" => Ok(60),
        "dca" => Ok(3_600),
        _ => Err(invalid("kind must be grid or dca")),
    }
}

fn estimate_candles(step: i64, from: i64, to: i64) -> i64 {
    let span = to.saturating_sub(from).max(0);
    span / step + 1
}

fn parse_request(value: &Value) -> Result<Request> {
    let kind = value
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if kind != "grid" && kind != "dca" {
        return Err(invalid("kind must be grid or dca"));
    }
    let market_id = value
        .get("market_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if market_id.is_empty() {
        return Err(invalid("market_id is required"));
    }
    let config = value.get("config").cloned().unwrap_or(Value::Null);
    if !config.is_object() {
        return Err(invalid("config must be an object"));
    }
    match kind.as_str() {
        "grid" => {
            grid::parse_config(&config)?;
        }
        "dca" => {
            dca::parse_config(&config)?;
        }
        _ => return Err(invalid("kind must be grid or dca")),
    }
    let from = parse_i64(value, "from")?;
    let to = parse_i64(value, "to")?;
    let oos_from = parse_i64(value, "oos_from")?;
    if from < 0 || oos_from < 0 || to < 0 {
        return Err(invalid("time must be non-negative"));
    }
    if from >= oos_from || oos_from >= to {
        return Err(invalid(
            "from must be before oos_from and oos_from before to",
        ));
    }
    let span = to
        .checked_sub(from)
        .ok_or_else(|| invalid("range is invalid"))?;
    if span > MAX_SPAN_SECONDS {
        return Err(invalid("range is longer than 366 days"));
    }
    Ok(Request {
        kind,
        market_id,
        config,
        from,
        to,
        oos_from,
        slippage_bps: parse_slippage(value)?,
    })
}

fn parse_i64(value: &Value, field: &str) -> Result<i64> {
    match value.get(field) {
        Some(Value::Number(number)) => number
            .as_i64()
            .ok_or_else(|| invalid(&format!("{field} must be a unix second"))),
        Some(Value::String(text)) => text
            .parse()
            .map_err(|_| invalid(&format!("{field} must be a unix second"))),
        _ => Err(invalid(&format!("{field} is required"))),
    }
}

fn parse_slippage(value: &Value) -> Result<u32> {
    let raw = match value.get("slippage_bps") {
        None | Some(Value::Null) => return Ok(SLIPPAGE_DEFAULT),
        Some(Value::Number(number)) => number
            .as_u64()
            .ok_or_else(|| invalid("slippage_bps is invalid"))?,
        Some(Value::String(text)) => text
            .parse::<u64>()
            .map_err(|_| invalid("slippage_bps is invalid"))?,
        _ => return Err(invalid("slippage_bps is invalid")),
    };
    let raw = u32::try_from(raw).map_err(|_| invalid("slippage_bps is at most 100"))?;
    match raw {
        0 => Ok(SLIPPAGE_DEFAULT),
        n if n <= SLIPPAGE_MAX => Ok(n),
        _ => Err(invalid("slippage_bps is at most 100")),
    }
}

fn unix_time(seconds: i64) -> Result<DateTime<Utc>> {
    DateTime::from_timestamp(seconds, 0).ok_or_else(|| invalid("time is out of range"))
}

fn invalid(message: &str) -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: message.to_string(),
    }
}

fn inflight() -> &'static Mutex<HashSet<Uuid>> {
    static SET: OnceLock<Mutex<HashSet<Uuid>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

fn claim(id: Uuid) -> bool {
    let mut guard = inflight()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    guard.insert(id)
}

fn release(id: Uuid) {
    let mut guard = inflight()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    guard.remove(&id);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(time: i64, low: u128, high: u128, close: u128) -> Bar {
        Bar {
            time,
            high,
            low,
            close,
        }
    }

    fn input(
        kind: &str,
        config: Value,
        candles: Vec<Bar>,
        from: i64,
        oos: i64,
        to: i64,
    ) -> SimInput {
        SimInput {
            kind: kind.to_string(),
            config,
            from,
            to,
            oos_from: oos,
            slippage_bps: SLIPPAGE_DEFAULT,
            tick: 1,
            lot: 1,
            min_size: 1,
            base_decimals: 0,
            maker_fee_bps: 0,
            vat_bps: 0,
            candles,
            fees: Vec::new(),
            require_schedule: false,
        }
    }

    fn grid_config() -> Value {
        json!({
            "lower_price": "100",
            "upper_price": "200",
            "levels": "2",
            "quote_budget": "1000",
            "spacing": "arithmetic"
        })
    }

    /// BT-1. A low that only touches `P` does not fill. The next low under `P` fills at `P`.
    #[test]
    fn bt_1_touch_does_not_fill_a_buy() {
        let candles = vec![
            bar(60, 140, 160, 150),
            bar(120, 100, 160, 150),
            bar(180, 99, 160, 150),
            bar(240, 150, 200, 150),
            bar(300, 150, 150, 150),
            bar(360, 150, 150, 150),
        ];
        let simulation = simulate(input("grid", grid_config(), candles, 120, 300, 420)).unwrap();
        assert_eq!(simulation.in_fills.len(), 1);
        assert_eq!(simulation.in_fills[0].time, 180);
        assert_eq!(simulation.in_fills[0].price, 100);
        assert_eq!(simulation.in_fills[0].side, Side::Buy);
        assert!(simulation.in_fills.iter().all(|fill| fill.time != 120));
        assert!(simulation.out_fills.is_empty());
    }

    /// BT-2. The place price is the previous close. The current bar's low, high and close differ.
    #[test]
    fn bt_2_decision_ignores_the_current_candle() {
        let config = json!({
            "quote_per_slice": "100",
            "interval_seconds": "3600",
            "max_quote_total": "100",
            "ceiling_price": null
        });
        let candles = vec![
            bar(0, 80, 130, 100),
            bar(3_600, 50, 70, 40),
            bar(7_200, 80, 80, 80),
            bar(10_800, 80, 80, 80),
            bar(14_400, 80, 80, 80),
        ];
        let simulation = simulate(input("dca", config, candles, 3_600, 10_800, 18_000)).unwrap();
        assert_eq!(simulation.in_fills.len(), 1);
        assert_eq!(simulation.in_fills[0].time, 3_600);
        assert_eq!(simulation.in_fills[0].price, 100);
        assert_eq!(simulation.in_fills[0].side, Side::Buy);
        assert!(simulation.out_fills.is_empty());
    }

    /// BT-3. The result object has no return-promise key.
    #[test]
    fn bt_3_result_json_omits_return_promises() {
        let candles = vec![
            bar(60, 140, 160, 150),
            bar(120, 100, 160, 150),
            bar(180, 99, 160, 150),
            bar(240, 150, 150, 150),
            bar(300, 150, 150, 150),
            bar(360, 150, 150, 150),
        ];
        let simulation = simulate(input("grid", grid_config(), candles, 120, 300, 420)).unwrap();
        assert_eq!(simulation.result.disclaimer, DISCLAIMER);
        let value = serde_json::to_value(&simulation.result).unwrap();
        assert_no_promise_keys(&value);
    }

    #[test]
    fn missing_candle_is_a_gap() {
        let candles = vec![
            bar(60, 150, 150, 150),
            bar(120, 150, 150, 150),
            bar(240, 150, 150, 150),
        ];
        let error = simulate(input("grid", grid_config(), candles, 120, 180, 300)).unwrap_err();
        assert!(matches!(error, ExchangeError::CandlesGap));
    }

    #[test]
    fn no_candle_before_from_is_invalid() {
        let candles = vec![bar(120, 150, 150, 150), bar(180, 150, 150, 150)];
        let error = simulate(input("grid", grid_config(), candles, 120, 180, 240)).unwrap_err();
        assert!(matches!(error, ExchangeError::InvalidParameter { .. }));
    }

    #[test]
    fn slippage_zero_uses_ten_bps() {
        let body = json!({
            "kind": "grid",
            "market_id": "ABC/XYZ",
            "config": grid_config(),
            "from": 120,
            "oos_from": 180,
            "to": 240,
            "slippage_bps": 0
        });
        assert_eq!(parse_request(&body).unwrap().slippage_bps, 10);
    }

    #[test]
    fn estimate_above_50_000_is_the_async_line() {
        let step = 60;
        let from = 0;
        let sync_to = from + (SYNC_CANDLE_LIMIT - 1) * step;
        let async_to = from + SYNC_CANDLE_LIMIT * step;
        assert_eq!(estimate_candles(step, from, sync_to), SYNC_CANDLE_LIMIT);
        assert!(estimate_candles(step, from, async_to) > SYNC_CANDLE_LIMIT);
    }

    fn assert_no_promise_keys(value: &Value) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    let lower = key.to_ascii_lowercase();
                    for banned in ["apy", "roi", "expected"] {
                        assert!(!lower.contains(banned), "{key}");
                    }
                    assert_no_promise_keys(child);
                }
            }
            Value::Array(items) => {
                for item in items {
                    assert_no_promise_keys(item);
                }
            }
            _ => {}
        }
    }
}
