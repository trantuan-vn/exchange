//! In-process grid and DCA. One task, one second, orders only through the engine channel.
//!
//! `command_id` is UUIDv5 of `{bot_id}:{intent}` under the fixed namespace. A restart resends the
//! stored id. Pause and resume bump `generation` so a replacement order is a new intent.
//! DCA intents carry generation (`dca:{slice}:g{generation}`) because a cancelled slice cannot
//! reuse the place command the engine already stored.

pub mod backtest;
mod dca;
mod fills;
mod grid;

use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, Mutex};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::db::bots::{BotRecord, LevelRecord, SliceRecord};
use crate::db::Db;
use crate::engine::pnl::venue_day_start;
use crate::errors::{ExchangeError, Result};
use crate::models::domain::{
    CancelCommand, CommandBody, EngineRequest, Order, OrderSource, OrderStatus, OrderType,
    PlaceCommand, Side,
};
use crate::venue;

pub const USER_BOT_COMMAND_NS: Uuid = Uuid::from_u128(0x6f1c2a40_9b3e_4d17_8a55_0c7e4b2d91aa);

const DCA_EXPIRE: Duration = Duration::from_secs(60);

/// Long backtests left `running`, including across a restart, are picked up this often.
const BACKTEST_POLL_TICKS: u64 = 5;

fn gate() -> &'static Mutex<()> {
    static GATE: OnceLock<Mutex<()>> = OnceLock::new();
    GATE.get_or_init(|| Mutex::new(()))
}

pub fn command_id(bot_id: Uuid, intent: &str) -> Uuid {
    Uuid::new_v5(
        &USER_BOT_COMMAND_NS,
        format!("{bot_id}:{intent}").as_bytes(),
    )
}

fn grid_intent(level: i32, cycle: i32, side: &str, generation: i32) -> String {
    format!("grid:{level}:{cycle}:{side}:g{generation}")
}

fn dca_intent(slice_index: i32, generation: i32) -> String {
    format!("dca:{slice_index}:g{generation}")
}

fn cancel_intent(order_id: Uuid) -> String {
    format!("cancel:{order_id}")
}

/// Starts after the matching engine. The first tick waits one second so recovery can finish.
pub fn spawn(db: Db, engine_tx: mpsc::Sender<EngineRequest>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(1));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await;
        let mut ticks: u64 = 0;
        loop {
            ticker.tick().await;
            if ticks % BACKTEST_POLL_TICKS == 0 {
                backtest::drive(db.clone());
            }
            ticks = ticks.wrapping_add(1);
            let _guard = gate().lock().await;
            if let Err(error) = tick(&db, &engine_tx).await {
                log::error!("user bot tick failed: {error}");
            }
        }
    })
}

pub async fn create_bot(
    db: &Db,
    account_id: Uuid,
    market_id: &str,
    kind: &str,
    config: &Value,
) -> Result<BotRecord> {
    let _guard = gate().lock().await;
    let (canonical, locked) = quote_lock(db, market_id, kind, config).await?;
    let id = Uuid::new_v4();
    db.insert_user_bot(
        id,
        account_id,
        venue::id(),
        market_id,
        kind,
        &canonical,
        locked,
    )
    .await?;
    db.user_bot_for_account(id, account_id).await
}

pub async fn arm_bot(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    account_id: Uuid,
    bot_id: Uuid,
    acknowledged: u128,
) -> Result<()> {
    let _guard = gate().lock().await;
    let bot = db.user_bot_for_account(bot_id, account_id).await?;
    if bot.status == "halted" {
        return Err(ExchangeError::BotHalted);
    }
    if bot.status != "draft" {
        return Err(invalid("bot is not a draft"));
    }
    placement_allowed(db, account_id).await?;
    let (canonical, locked) = quote_lock(db, &bot.market_id, &bot.kind, &bot.config).await?;
    if locked != acknowledged {
        return Err(ExchangeError::RiskAck);
    }
    db.mark_bot_running(bot_id, locked).await?;
    match bot.kind.as_str() {
        "grid" => arm_grid(db, engine, &bot, &canonical, locked).await?,
        "dca" => arm_dca(db, engine, &bot, locked).await?,
        _ => return Err(invalid("bot kind is invalid")),
    }
    let fresh = reload(db, bot_id).await?;
    reconcile(&db.clone(), engine, &fresh).await
}

pub async fn pause_bot(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    account_id: Uuid,
    bot_id: Uuid,
) -> Result<()> {
    let _guard = gate().lock().await;
    let bot = db.user_bot_for_account(bot_id, account_id).await?;
    match bot.status.as_str() {
        "running" => {}
        "halted" => return Err(ExchangeError::BotHalted),
        _ => return Err(invalid("bot is not running")),
    }
    let generation = db.bump_bot_generation(bot_id, "paused").await?;
    let detail = match bot.kind.as_str() {
        "grid" => pause_grid(db, engine, &bot).await?,
        "dca" => pause_dca(db, engine, &bot).await?,
        _ => json!({}),
    };
    db.insert_bot_event(
        bot_id,
        "paused",
        &json!({ "generation": generation, "resume": detail }),
    )
    .await?;
    Ok(())
}

pub async fn resume_bot(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    account_id: Uuid,
    bot_id: Uuid,
) -> Result<()> {
    let _guard = gate().lock().await;
    let bot = db.user_bot_for_account(bot_id, account_id).await?;
    match bot.status.as_str() {
        "paused" => {}
        "halted" => return Err(ExchangeError::BotHalted),
        _ => return Err(invalid("bot is not paused")),
    }
    placement_allowed(db, account_id).await?;
    let generation = db.bump_bot_generation(bot_id, "running").await?;
    let paused = db.latest_bot_event_kind(bot_id, "paused").await?;
    let resume = paused
        .as_ref()
        .and_then(|detail| detail.get("resume"))
        .cloned()
        .unwrap_or_else(|| json!({}));
    match bot.kind.as_str() {
        "grid" => resume_grid(db, engine, &bot, generation, &resume).await?,
        "dca" => resume_dca(db, engine, bot_id).await?,
        _ => return Err(invalid("bot kind is invalid")),
    }
    db.insert_bot_event(bot_id, "resumed", &json!({ "generation": generation }))
        .await?;
    let fresh = reload(db, bot_id).await?;
    reconcile(db, engine, &fresh).await
}

pub async fn stop_bot(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    account_id: Uuid,
    bot_id: Uuid,
) -> Result<()> {
    let _guard = gate().lock().await;
    let bot = db.user_bot_for_account(bot_id, account_id).await?;
    match bot.status.as_str() {
        "running" | "paused" | "halted" => {}
        "stopped" => return Err(invalid("bot is stopped")),
        _ => return Err(invalid("bot cannot be stopped")),
    }
    finish_stopped(db, engine, &bot).await
}

async fn tick(db: &Db, engine: &mpsc::Sender<EngineRequest>) -> Result<()> {
    let venue_id = venue::id();
    let live = db.list_live_user_bots(venue_id).await?;
    if !db.user_bots_enabled(venue_id).await? {
        let mut seen = std::collections::HashSet::new();
        for bot in &live {
            if seen.insert(bot.account_id) {
                cancel_account_bot_orders(db, engine, bot.account_id, bot.id).await?;
            }
            halt_bot(db, bot, "venue").await?;
        }
        return Ok(());
    }
    let mut accounts = Vec::new();
    for bot in &live {
        if !accounts.contains(&bot.account_id) {
            accounts.push(bot.account_id);
        }
    }
    for account_id in accounts {
        if loss_hit(db, account_id).await? {
            let mut seen = false;
            for bot in live.iter().filter(|bot| bot.account_id == account_id) {
                if !seen {
                    cancel_account_bot_orders(db, engine, account_id, bot.id).await?;
                    seen = true;
                }
                halt_bot(db, bot, "daily_loss").await?;
            }
        }
    }
    let running = db.list_live_user_bots(venue_id).await?;
    for bot in running.into_iter().filter(|bot| bot.status == "running") {
        if let Err(error) = reconcile(db, engine, &bot).await {
            log::error!("user bot {} tick: {error}", bot.id);
        }
    }
    Ok(())
}

async fn reconcile(db: &Db, engine: &mpsc::Sender<EngineRequest>, bot: &BotRecord) -> Result<()> {
    if bot.status != "running" {
        return Ok(());
    }
    match bot.kind.as_str() {
        "grid" => {
            for _ in 0..8 {
                if !sync_grid(db, engine, bot.id).await? {
                    break;
                }
            }
        }
        "dca" => sync_dca(db, engine, bot.id).await?,
        _ => {}
    }
    Ok(())
}

async fn arm_grid(
    db: &Db,
    _engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
    _canonical: &Value,
    locked: u128,
) -> Result<()> {
    let config = grid::parse_config(&bot.config)?;
    let market = db.get_market(&bot.market_id).await?;
    let base = db.get_token(&market.base_ticker).await?;
    let reference = reference_price(db, &bot.market_id).await?;
    let planned = grid::plan(
        &config,
        market.tick_size,
        market.lot_size,
        market.min_size,
        base.decimals,
        reference,
    )?;
    for (index, price) in planned.prices.iter().enumerate() {
        let buy = planned.buys.iter().find(|buy| buy.index == index);
        let level = LevelRecord {
            level_index: index as i32,
            price: *price,
            cycle: 0,
            buy_status: if buy.is_some() {
                "open".to_string()
            } else {
                "idle".to_string()
            },
            sell_status: "idle".to_string(),
            buy_command_id: buy
                .map(|_| command_id(bot.id, &grid_intent(index as i32, 0, "buy", bot.generation))),
            sell_command_id: None,
            buy_order_id: None,
            sell_order_id: None,
        };
        db.insert_bot_level(bot.id, &level).await?;
    }
    db.insert_bot_event(
        bot.id,
        "armed",
        &json!({
            "reference": reference.to_string(),
            "quote_each": planned.quote_each.to_string(),
            "max_quote_locked": locked.to_string(),
            "buys": planned.buys.iter().map(|buy| json!({
                "level": buy.index,
                "price": buy.price.to_string(),
                "size": buy.size.to_string(),
            })).collect::<Vec<_>>(),
        }),
    )
    .await?;
    Ok(())
}

async fn sync_grid(db: &Db, engine: &mpsc::Sender<EngineRequest>, bot_id: Uuid) -> Result<bool> {
    let bot = reload(db, bot_id).await?;
    if bot.status != "running" {
        return Ok(false);
    }
    let market = db.get_market(&bot.market_id).await?;
    let base = db.get_token(&market.base_ticker).await?;
    let mut levels = db.list_bot_levels(bot_id).await?;
    let mut changed = false;
    for index in 0..levels.len() {
        if levels[index].buy_status == "open" {
            let size = buy_size(
                db,
                bot_id,
                levels[index].level_index,
                levels[index].price,
                base.decimals,
            )
            .await?;
            let command_id = levels[index]
                .buy_command_id
                .ok_or_else(|| invalid("open buy has no command"))?;
            let order_id = ensure_placed(
                db,
                engine,
                bot.account_id,
                &bot.market_id,
                command_id,
                Side::Buy,
                levels[index].price,
                size,
            )
            .await?;
            levels[index].buy_order_id = Some(order_id);
            db.save_bot_level(bot_id, &levels[index]).await?;
            record_order(db, &bot, order_id).await?;
            let order = require_order(db, order_id).await?;
            if order.status == OrderStatus::Filled {
                let received = fills::base_on_order(db, bot_id, order_id, true).await?;
                if db
                    .settle_buy_fill(bot_id, levels[index].level_index, received)
                    .await?
                {
                    levels[index].buy_status = "filled".to_string();
                    db.insert_bot_event(
                        bot_id,
                        "filled",
                        &json!({
                            "side": "buy",
                            "level": levels[index].level_index,
                            "order_id": order_id,
                            "base": received.to_string(),
                        }),
                    )
                    .await?;
                    changed = true;
                }
            }
        }
        if levels[index].sell_status == "open" {
            let origin = index.checked_sub(1);
            let fallback = match origin.and_then(|origin| levels[origin].buy_order_id) {
                Some(buy_order) => fills::base_on_order(db, bot_id, buy_order, true).await?,
                None => 0,
            };
            let command_id = levels[index]
                .sell_command_id
                .ok_or_else(|| invalid("open sell has no command"))?;
            if fallback == 0 && db.load_command(command_id).await?.is_none() {
                continue;
            }
            let order_id = ensure_placed(
                db,
                engine,
                bot.account_id,
                &bot.market_id,
                command_id,
                Side::Sell,
                levels[index].price,
                fallback,
            )
            .await?;
            levels[index].sell_order_id = Some(order_id);
            db.save_bot_level(bot_id, &levels[index]).await?;
            record_order(db, &bot, order_id).await?;
            let order = require_order(db, order_id).await?;
            if order.status == OrderStatus::Filled {
                let sold = fills::base_on_order(db, bot_id, order_id, false).await?;
                let origin_level = origin.map(|origin| levels[origin].level_index);
                if db
                    .settle_sell_fill(bot_id, levels[index].level_index, origin_level, sold)
                    .await?
                {
                    db.insert_bot_event(
                        bot_id,
                        "filled",
                        &json!({
                            "side": "sell",
                            "level": levels[index].level_index,
                            "order_id": order_id,
                            "base": sold.to_string(),
                        }),
                    )
                    .await?;
                    changed = true;
                    if let Some(origin) = origin {
                        place_cycled_buy(db, engine, &bot, origin, base.decimals).await?;
                    }
                }
            }
        }
    }
    if place_due_sells(db, engine, bot_id).await? {
        changed = true;
    }
    Ok(changed)
}

async fn place_cycled_buy(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
    origin: usize,
    decimals: u8,
) -> Result<()> {
    let bot = reload(db, bot.id).await?;
    let mut levels = db.list_bot_levels(bot.id).await?;
    let level = &mut levels[origin];
    let size = buy_size(db, bot.id, level.level_index, level.price, decimals).await?;
    let cid = command_id(
        bot.id,
        &grid_intent(level.level_index, level.cycle, "buy", bot.generation),
    );
    level.buy_status = "open".to_string();
    level.buy_command_id = Some(cid);
    level.buy_order_id = None;
    let price = level.price;
    let index = level.level_index;
    db.save_bot_level(bot.id, level).await?;
    let order_id = ensure_placed(
        db,
        engine,
        bot.account_id,
        &bot.market_id,
        cid,
        Side::Buy,
        price,
        size,
    )
    .await?;
    let mut levels = db.list_bot_levels(bot.id).await?;
    levels[origin].buy_order_id = Some(order_id);
    db.save_bot_level(bot.id, &levels[origin]).await?;
    db.insert_bot_event(
        bot.id,
        "placed",
        &json!({
            "side": "buy",
            "level": index,
            "order_id": order_id,
            "command_id": cid,
        }),
    )
    .await?;
    Ok(())
}

async fn place_due_sells(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot_id: Uuid,
) -> Result<bool> {
    let bot = reload(db, bot_id).await?;
    let levels = db.list_bot_levels(bot_id).await?;
    let mut placed = false;
    for index in 0..levels.len().saturating_sub(1) {
        if levels[index].buy_status != "filled" || levels[index + 1].sell_status != "idle" {
            continue;
        }
        let Some(buy_order) = levels[index].buy_order_id else {
            continue;
        };
        let received = fills::base_on_order(db, bot_id, buy_order, true).await?;
        let fresh = reload(db, bot_id).await?;
        let Some(size) = grid::sell_quantity(fresh.base_bought, fresh.base_sold, received) else {
            continue;
        };
        let mut levels = db.list_bot_levels(bot_id).await?;
        if levels[index + 1].sell_status != "idle" {
            continue;
        }
        let price = levels[index + 1].price;
        let sell_level = levels[index + 1].level_index;
        let cid = command_id(
            bot_id,
            &grid_intent(sell_level, levels[index].cycle, "sell", fresh.generation),
        );
        levels[index + 1].sell_status = "open".to_string();
        levels[index + 1].sell_command_id = Some(cid);
        db.save_bot_level(bot_id, &levels[index + 1]).await?;
        let order_id = ensure_placed(
            db,
            engine,
            fresh.account_id,
            &fresh.market_id,
            cid,
            Side::Sell,
            price,
            size,
        )
        .await?;
        let mut levels = db.list_bot_levels(bot_id).await?;
        levels[index + 1].sell_order_id = Some(order_id);
        db.save_bot_level(bot_id, &levels[index + 1]).await?;
        db.insert_bot_event(
            bot_id,
            "placed",
            &json!({
                "side": "sell",
                "level": sell_level,
                "order_id": order_id,
                "command_id": cid,
                "size": size.to_string(),
            }),
        )
        .await?;
        placed = true;
    }
    let _ = bot;
    Ok(placed)
}

async fn buy_size(
    db: &Db,
    bot_id: Uuid,
    level_index: i32,
    price: u128,
    decimals: u8,
) -> Result<u128> {
    if let Some(detail) = db.latest_bot_event_kind(bot_id, "armed").await? {
        if let Some(buys) = detail.get("buys").and_then(Value::as_array) {
            for buy in buys {
                if buy.get("level").and_then(Value::as_i64) == Some(i64::from(level_index)) {
                    if let Some(size) = buy.get("size").and_then(Value::as_str) {
                        return size.parse().map_err(|_| invalid("armed size"));
                    }
                }
            }
        }
        if let Some(quote_each) = detail.get("quote_each").and_then(Value::as_str) {
            let quote_each: u128 = quote_each.parse().map_err(|_| invalid("quote_each"))?;
            return grid::limit_size(quote_each, price, decimals);
        }
    }
    Err(invalid("grid buy size is missing"))
}

#[derive(Debug, Serialize, Deserialize)]
struct PausedGrid {
    orders: Vec<PausedOrder>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PausedOrder {
    level_index: i32,
    side: String,
    cycle: i32,
    price: String,
    size: String,
}

async fn pause_grid(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
) -> Result<Value> {
    let mut levels = db.list_bot_levels(bot.id).await?;
    let mut orders = Vec::new();
    for level in &mut levels {
        if level.buy_status == "open" {
            let order = live_order(db, level.buy_order_id, level.buy_command_id).await?;
            if order
                .as_ref()
                .is_some_and(|order| order.status == OrderStatus::Filled)
            {
                let order = order.unwrap();
                record_order(db, bot, order.id).await?;
                let received = fills::base_on_order(db, bot.id, order.id, true).await?;
                db.settle_buy_fill(bot.id, level.level_index, received)
                    .await?;
                level.buy_status = "filled".to_string();
                level.buy_order_id = Some(order.id);
            } else {
                if let Some(order) = order.as_ref() {
                    if matches!(
                        order.status,
                        OrderStatus::Pending | OrderStatus::PartiallyFilled
                    ) {
                        cancel_order(db, engine, bot.id, bot.account_id, order.id).await?;
                    }
                }
                let size = order.as_ref().map(|order| order.size).unwrap_or(0);
                orders.push(PausedOrder {
                    level_index: level.level_index,
                    side: "buy".to_string(),
                    cycle: level.cycle,
                    price: level.price.to_string(),
                    size: size.to_string(),
                });
                level.buy_status = "idle".to_string();
                level.buy_command_id = None;
                level.buy_order_id = None;
            }
        }
        if level.sell_status == "open" {
            let order = live_order(db, level.sell_order_id, level.sell_command_id).await?;
            if order
                .as_ref()
                .is_some_and(|order| order.status == OrderStatus::Filled)
            {
                let order = order.unwrap();
                record_order(db, bot, order.id).await?;
                let sold = fills::base_on_order(db, bot.id, order.id, false).await?;
                db.settle_sell_fill(bot.id, level.level_index, None, sold)
                    .await?;
                level.sell_status = "idle".to_string();
                level.sell_command_id = None;
                level.sell_order_id = None;
            } else {
                if let Some(order) = order.as_ref() {
                    if matches!(
                        order.status,
                        OrderStatus::Pending | OrderStatus::PartiallyFilled
                    ) {
                        cancel_order(db, engine, bot.id, bot.account_id, order.id).await?;
                    }
                }
                let size = order.as_ref().map(|order| order.size).unwrap_or(0);
                orders.push(PausedOrder {
                    level_index: level.level_index,
                    side: "sell".to_string(),
                    cycle: level.cycle,
                    price: level.price.to_string(),
                    size: size.to_string(),
                });
                level.sell_status = "idle".to_string();
                level.sell_command_id = None;
                level.sell_order_id = None;
            }
        }
        db.save_bot_level(bot.id, level).await?;
    }
    Ok(serde_json::to_value(PausedGrid { orders }).unwrap_or_else(|_| json!({})))
}

async fn resume_grid(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
    generation: i32,
    resume: &Value,
) -> Result<()> {
    let paused: PausedGrid =
        serde_json::from_value(resume.clone()).unwrap_or(PausedGrid { orders: Vec::new() });
    let mut levels = db.list_bot_levels(bot.id).await?;
    for order in paused.orders {
        let Some(level) = levels
            .iter_mut()
            .find(|level| level.level_index == order.level_index)
        else {
            continue;
        };
        let price: u128 = order.price.parse().map_err(|_| invalid("paused price"))?;
        let size: u128 = order.size.parse().map_err(|_| invalid("paused size"))?;
        if size == 0 {
            continue;
        }
        let cid = command_id(
            bot.id,
            &grid_intent(order.level_index, order.cycle, &order.side, generation),
        );
        let side = if order.side == "sell" {
            level.sell_status = "open".to_string();
            level.sell_command_id = Some(cid);
            level.cycle = order.cycle;
            Side::Sell
        } else {
            level.buy_status = "open".to_string();
            level.buy_command_id = Some(cid);
            level.cycle = order.cycle;
            Side::Buy
        };
        db.save_bot_level(bot.id, level).await?;
        let order_id = ensure_placed(
            db,
            engine,
            bot.account_id,
            &bot.market_id,
            cid,
            side,
            price,
            size,
        )
        .await?;
        let mut fresh = db.list_bot_levels(bot.id).await?;
        if let Some(level) = fresh
            .iter_mut()
            .find(|level| level.level_index == order.level_index)
        {
            if order.side == "sell" {
                level.sell_order_id = Some(order_id);
            } else {
                level.buy_order_id = Some(order_id);
            }
            db.save_bot_level(bot.id, level).await?;
        }
        db.insert_bot_event(
            bot.id,
            "placed",
            &json!({
                "side": order.side,
                "level": order.level_index,
                "order_id": order_id,
                "command_id": cid,
            }),
        )
        .await?;
        levels = db.list_bot_levels(bot.id).await?;
    }
    Ok(())
}

async fn arm_dca(
    db: &Db,
    _engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
    locked: u128,
) -> Result<()> {
    let config = dca::parse_config(&bot.config)?;
    let now = chrono::Utc::now();
    for index in 0..config_slice_count(&config)? {
        db.insert_bot_slice(
            bot.id,
            &SliceRecord {
                slice_index: index,
                due_at: now + chrono::Duration::seconds(config.interval_seconds * i64::from(index)),
                command_id: None,
                order_id: None,
                status: "scheduled".to_string(),
            },
        )
        .await?;
    }
    db.insert_bot_event(
        bot.id,
        "armed",
        &json!({
            "max_quote_locked": locked.to_string(),
            "quote_per_slice": config.quote_per_slice.to_string(),
            "interval_seconds": config.interval_seconds,
            "ceiling_price": config.ceiling_price.map(|price| price.to_string()),
        }),
    )
    .await?;
    Ok(())
}

fn config_slice_count(config: &dca::DcaConfig) -> Result<i32> {
    let count = config.max_quote_total / config.quote_per_slice;
    i32::try_from(count).map_err(|_| invalid("too many slices"))
}

async fn sync_dca(db: &Db, engine: &mpsc::Sender<EngineRequest>, bot_id: Uuid) -> Result<()> {
    let bot = reload(db, bot_id).await?;
    if bot.status != "running" {
        return Ok(());
    }
    let config = dca::parse_config(&bot.config)?;
    let market = db.get_market(&bot.market_id).await?;
    let base = db.get_token(&market.base_ticker).await?;
    let mut slices = db.list_bot_slices(bot_id).await?;
    let now = chrono::Utc::now();
    for slice in &mut slices {
        if slice.status != "open" {
            continue;
        }
        let Some(command_id) = slice.command_id else {
            continue;
        };
        let order_id = match slice.order_id {
            Some(id) => id,
            None => match db.order_id_for_command(command_id).await? {
                Some(id) => id,
                None => continue,
            },
        };
        slice.order_id = Some(order_id);
        db.save_bot_slice(bot_id, slice).await?;
        record_order(db, &bot, order_id).await?;
        let order = require_order(db, order_id).await?;
        if order.status == OrderStatus::Filled {
            let quote = fills::quote_on_order(db, bot_id, order_id).await?;
            if db
                .settle_slice(bot_id, slice.slice_index, "filled", quote)
                .await?
            {
                db.insert_bot_event(
                    bot_id,
                    "filled",
                    &json!({"slice": slice.slice_index, "order_id": order_id}),
                )
                .await?;
            }
            continue;
        }
        let age = now - order.created_at;
        if age >= chrono::Duration::from_std(DCA_EXPIRE).unwrap_or(chrono::Duration::seconds(60))
            && matches!(
                order.status,
                OrderStatus::Pending | OrderStatus::PartiallyFilled
            )
        {
            cancel_order(db, engine, bot_id, bot.account_id, order.id).await?;
            record_order(db, &bot, order.id).await?;
            let again = require_order(db, order.id).await?;
            let quote = fills::quote_on_order(db, bot_id, order.id).await?;
            let status = if again.status == OrderStatus::Filled {
                "filled"
            } else {
                "expired"
            };
            if db
                .settle_slice(bot_id, slice.slice_index, status, quote)
                .await?
            {
                db.insert_bot_event(
                    bot_id,
                    if status == "filled" {
                        "filled"
                    } else {
                        "cancelled"
                    },
                    &json!({"slice": slice.slice_index, "order_id": order.id, "status": status}),
                )
                .await?;
            }
        }
    }
    let bot = reload(db, bot_id).await?;
    if bot.quote_spent.saturating_add(config.quote_per_slice) > bot.max_quote_locked.unwrap_or(0) {
        finish_stopped(db, engine, &bot).await?;
        return Ok(());
    }
    let mut slices = db.list_bot_slices(bot_id).await?;
    for slice in &mut slices {
        if slice.status != "scheduled" || slice.due_at > now {
            continue;
        }
        let bot = reload(db, bot_id).await?;
        if bot.status != "running" {
            return Ok(());
        }
        if bot.quote_spent.saturating_add(config.quote_per_slice)
            > bot.max_quote_locked.unwrap_or(0)
        {
            finish_stopped(db, engine, &bot).await?;
            return Ok(());
        }
        let Some(reference) = db.reference_price(&bot.market_id).await? else {
            log::warn!("dca {} has no reference price", bot.id);
            continue;
        };
        let price = dca::place_price(reference, config.ceiling_price);
        let size = grid::limit_size(config.quote_per_slice, price, base.decimals)?;
        if size < market.min_size || size % market.lot_size != 0 || price % market.tick_size != 0 {
            log::warn!(
                "dca {} slice {} does not fit the market",
                bot.id,
                slice.slice_index
            );
            continue;
        }
        let cid = command_id(bot.id, &dca_intent(slice.slice_index, bot.generation));
        slice.command_id = Some(cid);
        slice.status = "open".to_string();
        db.save_bot_slice(bot_id, slice).await?;
        let order_id = ensure_placed(
            db,
            engine,
            bot.account_id,
            &bot.market_id,
            cid,
            Side::Buy,
            price,
            size,
        )
        .await?;
        slice.order_id = Some(order_id);
        db.save_bot_slice(bot_id, slice).await?;
        db.insert_bot_event(
            bot_id,
            "placed",
            &json!({
                "slice": slice.slice_index,
                "order_id": order_id,
                "command_id": cid,
            }),
        )
        .await?;
    }
    Ok(())
}

async fn pause_dca(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
) -> Result<Value> {
    let mut slices = db.list_bot_slices(bot.id).await?;
    for slice in &mut slices {
        if slice.status != "open" {
            continue;
        }
        if let Some(order) = live_order(db, slice.order_id, slice.command_id).await? {
            if matches!(
                order.status,
                OrderStatus::Pending | OrderStatus::PartiallyFilled
            ) {
                cancel_order(db, engine, bot.id, bot.account_id, order.id).await?;
            }
            record_order(db, bot, order.id).await?;
            let quote = fills::quote_on_order(db, bot.id, order.id).await?;
            if order.filled_size == 0 {
                slice.status = "scheduled".to_string();
                slice.command_id = None;
                slice.order_id = None;
                db.save_bot_slice(bot.id, slice).await?;
            } else if db
                .settle_slice(bot.id, slice.slice_index, "expired", quote)
                .await?
            {
                slice.status = "expired".to_string();
            }
        } else {
            slice.status = "scheduled".to_string();
            slice.command_id = None;
            db.save_bot_slice(bot.id, slice).await?;
        }
    }
    Ok(json!({ "slices": "scheduled" }))
}

async fn resume_dca(db: &Db, engine: &mpsc::Sender<EngineRequest>, bot_id: Uuid) -> Result<()> {
    sync_dca(db, engine, bot_id).await
}

async fn finish_stopped(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
) -> Result<()> {
    cancel_tracked(db, engine, bot).await?;
    if bot.status != "stopped" {
        db.set_bot_status(bot.id, "stopped", bot.halt_reason.as_deref())
            .await?;
        db.insert_bot_event(bot.id, "stopped", &json!({})).await?;
    }
    Ok(())
}

async fn halt_bot(db: &Db, bot: &BotRecord, reason: &str) -> Result<()> {
    if !matches!(bot.status.as_str(), "running" | "paused") {
        return Ok(());
    }
    let mut levels = db.list_bot_levels(bot.id).await?;
    for level in &mut levels {
        if level.buy_status == "open" {
            level.buy_status = "idle".to_string();
            level.buy_command_id = None;
            level.buy_order_id = None;
        }
        if level.sell_status == "open" {
            level.sell_status = "idle".to_string();
            level.sell_command_id = None;
            level.sell_order_id = None;
        }
        db.save_bot_level(bot.id, level).await?;
    }
    db.set_bot_status(bot.id, "halted", Some(reason)).await?;
    db.insert_bot_event(bot.id, "halted", &json!({ "reason": reason }))
        .await?;
    Ok(())
}

async fn cancel_tracked(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot: &BotRecord,
) -> Result<()> {
    let levels = db.list_bot_levels(bot.id).await?;
    for level in &levels {
        if level.buy_status == "open" {
            if let Some(order) = live_order(db, level.buy_order_id, level.buy_command_id).await? {
                if matches!(
                    order.status,
                    OrderStatus::Pending | OrderStatus::PartiallyFilled
                ) {
                    cancel_order(db, engine, bot.id, bot.account_id, order.id).await?;
                }
            }
        }
        if level.sell_status == "open" {
            if let Some(order) = live_order(db, level.sell_order_id, level.sell_command_id).await? {
                if matches!(
                    order.status,
                    OrderStatus::Pending | OrderStatus::PartiallyFilled
                ) {
                    cancel_order(db, engine, bot.id, bot.account_id, order.id).await?;
                }
            }
        }
    }
    let mut levels = db.list_bot_levels(bot.id).await?;
    for level in &mut levels {
        if level.buy_status == "open" {
            level.buy_status = "idle".to_string();
            level.buy_command_id = None;
            level.buy_order_id = None;
        }
        if level.sell_status == "open" {
            level.sell_status = "idle".to_string();
            level.sell_command_id = None;
            level.sell_order_id = None;
        }
        db.save_bot_level(bot.id, level).await?;
    }
    let slices = db.list_bot_slices(bot.id).await?;
    for slice in &slices {
        if slice.status == "open" {
            if let Some(order) = live_order(db, slice.order_id, slice.command_id).await? {
                if matches!(
                    order.status,
                    OrderStatus::Pending | OrderStatus::PartiallyFilled
                ) {
                    cancel_order(db, engine, bot.id, bot.account_id, order.id).await?;
                }
            }
        }
    }
    Ok(())
}

async fn cancel_account_bot_orders(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    account_id: Uuid,
    event_bot: Uuid,
) -> Result<()> {
    let orders = db.open_user_bot_orders(account_id).await?;
    for order_id in orders {
        cancel_order(db, engine, event_bot, account_id, order_id).await?;
    }
    Ok(())
}

async fn cancel_order(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    bot_id: Uuid,
    account_id: Uuid,
    order_id: Uuid,
) -> Result<()> {
    let command_id = command_id(bot_id, &cancel_intent(order_id));
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    engine
        .send(EngineRequest::Cancel(CancelCommand {
            command_id,
            account_id,
            order_id,
            request: CommandBody::Cancel {
                order_id: order_id.to_string(),
            },
            ip: None,
            device_id: None,
            response_tx: Some(response_tx),
        }))
        .await
        .map_err(|_| ExchangeError::EngineSendFailed)?;
    match response_rx
        .await
        .map_err(|_| ExchangeError::EngineReceiveFailed)?
    {
        Ok(_) => {
            db.insert_bot_event(bot_id, "cancelled", &json!({ "order_id": order_id }))
                .await?;
            Ok(())
        }
        Err(ExchangeError::OrderNotFound) => {
            db.insert_bot_event(
                bot_id,
                "cancelled",
                &json!({ "order_id": order_id, "code": "ORDER_NOT_FOUND" }),
            )
            .await?;
            Ok(())
        }
        Err(error) => Err(error),
    }
}

async fn ensure_placed(
    db: &Db,
    engine: &mpsc::Sender<EngineRequest>,
    account_id: Uuid,
    market_id: &str,
    command_id: Uuid,
    side: Side,
    price: u128,
    size: u128,
) -> Result<Uuid> {
    let (side, price, size) = match db.load_command(command_id).await? {
        Some(stored) => match stored.request {
            CommandBody::Place {
                side,
                price,
                size,
                order_type,
                market_id: stored_market,
            } => {
                if order_type != OrderType::Limit || stored_market != market_id {
                    return Err(ExchangeError::CommandConflict);
                }
                let price = price.parse().map_err(|_| ExchangeError::InvalidPrice)?;
                let size = size.parse().map_err(|_| ExchangeError::InvalidSize)?;
                (side, price, size)
            }
            _ => return Err(ExchangeError::CommandConflict),
        },
        None => (side, price, size),
    };
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();
    engine
        .send(EngineRequest::Place(PlaceCommand {
            command_id,
            account_id,
            order_id: Uuid::new_v4(),
            market_id: market_id.to_string(),
            side,
            order_type: OrderType::Limit,
            price,
            size,
            request: CommandBody::Place {
                market_id: market_id.to_string(),
                side,
                order_type: OrderType::Limit,
                price: price.to_string(),
                size: size.to_string(),
            },
            ip: None,
            device_id: None,
            source: Some(OrderSource::UserBot),
            response_tx: Some(response_tx),
        }))
        .await
        .map_err(|_| ExchangeError::EngineSendFailed)?;
    let placed = response_rx
        .await
        .map_err(|_| ExchangeError::EngineReceiveFailed)??;
    Uuid::parse_str(&placed.order.id).map_err(|_| invalid("order id"))
}

async fn live_order(
    db: &Db,
    order_id: Option<Uuid>,
    command_id: Option<Uuid>,
) -> Result<Option<Order>> {
    if let Some(order_id) = order_id {
        if let Some(order) = db.find_order(order_id).await? {
            return Ok(Some(order));
        }
    }
    if let Some(command_id) = command_id {
        return db.find_order_by_command(command_id).await;
    }
    Ok(None)
}

async fn require_order(db: &Db, order_id: Uuid) -> Result<Order> {
    db.find_order(order_id)
        .await?
        .ok_or(ExchangeError::OrderNotFound)
}

async fn record_order(db: &Db, bot: &BotRecord, order_id: Uuid) -> Result<()> {
    fills::record_new_fills(db, bot, order_id).await
}

async fn quote_lock(db: &Db, market_id: &str, kind: &str, config: &Value) -> Result<(Value, u128)> {
    let market = db.get_market(market_id).await?;
    if market.venue_id != venue::id() {
        return Err(ExchangeError::MarketNotFound {
            market_id: market_id.to_string(),
        });
    }
    let base = db.get_token(&market.base_ticker).await?;
    let reference = reference_price(db, market_id).await?;
    match kind {
        "grid" => {
            let parsed = grid::parse_config(config)?;
            let planned = grid::plan(
                &parsed,
                market.tick_size,
                market.lot_size,
                market.min_size,
                base.decimals,
                reference,
            )?;
            Ok((grid::canonical(&parsed), planned.max_quote_locked))
        }
        "dca" => {
            let parsed = dca::parse_config(config)?;
            let planned = dca::plan(
                &parsed,
                market.tick_size,
                market.lot_size,
                market.min_size,
                base.decimals,
                reference,
            )?;
            Ok((dca::canonical(&parsed), planned.max_quote_locked))
        }
        _ => Err(invalid("kind must be grid or dca")),
    }
}

async fn reference_price(db: &Db, market_id: &str) -> Result<u128> {
    db.reference_price(market_id)
        .await?
        .ok_or_else(|| invalid("no reference price"))
}

async fn placement_allowed(db: &Db, account_id: Uuid) -> Result<()> {
    if !db.user_bots_enabled(venue::id()).await? {
        return Err(ExchangeError::BotHalted);
    }
    if loss_hit(db, account_id).await? {
        return Err(ExchangeError::DailyLoss);
    }
    Ok(())
}

async fn loss_hit(db: &Db, account_id: Uuid) -> Result<bool> {
    let caps = db.effective_risk_caps(account_id).await?;
    let loss = db
        .daily_loss_quote(account_id, venue_day_start(chrono::Utc::now()))
        .await?;
    Ok(loss >= caps.max_daily_loss_quote)
}

async fn reload(db: &Db, bot_id: Uuid) -> Result<BotRecord> {
    db.user_bot(bot_id).await?.ok_or(ExchangeError::BotNotFound)
}

fn invalid(message: &str) -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_namespace_matches_the_spec() {
        assert_eq!(
            USER_BOT_COMMAND_NS.to_string(),
            "6f1c2a40-9b3e-4d17-8a55-0c7e4b2d91aa"
        );
    }

    #[test]
    fn the_same_intent_keeps_the_same_command() {
        let bot = Uuid::from_u128(1);
        let first = command_id(bot, &grid_intent(0, 0, "buy", 0));
        let again = command_id(bot, &grid_intent(0, 0, "buy", 0));
        let next_generation = command_id(bot, &grid_intent(0, 0, "buy", 1));
        assert_eq!(first, again);
        assert_ne!(first, next_generation);
        assert_ne!(first, command_id(bot, &dca_intent(0, 0)));
    }
}
