//! `market_seq` rows are written in the same transaction as the ledger.
//! Standby applies them. It does not match them again.

use std::collections::HashMap;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::db::{Postgres, Transaction};
use crate::engine::orderbook::Orderbooks;
use crate::errors::ExchangeError;
use crate::models::domain::{Order, OrderStatus, OrderType, Side};
use crate::venue;

#[derive(Clone)]
pub struct SeqRow {
    pub market_id: String,
    pub kind: String,
    pub state: String,
    pub apply: Value,
}

pub fn empty_apply() -> Value {
    json!({
        "maker_fills": [],
        "rest": null,
        "remove_order_ids": []
    })
}

pub struct MakerApply {
    pub order_id: Uuid,
    pub fill_size: u128,
    pub quote_locked: u128,
}

pub fn place_apply(fills: &[MakerApply], rest: Option<&Order>) -> Value {
    let maker_fills: Vec<Value> = fills
        .iter()
        .map(|fill| {
            json!({
                "order_id": fill.order_id,
                "fill_size": fill.fill_size.to_string(),
                "quote_locked": fill.quote_locked.to_string(),
            })
        })
        .collect();
    json!({
        "maker_fills": maker_fills,
        "rest": rest.map(rest_value),
        "remove_order_ids": [],
    })
}

pub fn cancel_apply(order_ids: &[Uuid]) -> Value {
    json!({
        "maker_fills": [],
        "rest": null,
        "remove_order_ids": order_ids,
    })
}

fn rest_value(order: &Order) -> Value {
    json!({
        "id": order.id,
        "account_id": order.account_id,
        "command_id": order.command_id,
        "market_id": order.market_id,
        "price": order.price.to_string(),
        "size": order.size.to_string(),
        "side": order.side,
        "order_type": order.order_type,
        "status": order.status,
        "filled_size": order.filled_size.to_string(),
        "created_at": order.created_at,
        "updated_at": order.updated_at,
        "quote_locked": order.quote_locked.to_string(),
        "lock_price": order.lock_price.to_string(),
    })
}

pub async fn insert(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    epoch: i64,
    row: &SeqRow,
) -> Result<i64, ExchangeError> {
    let seq: i64 = sqlx::query_scalar(
        "INSERT INTO market_seq (
            venue_id, market_id, market_seq, command_id, epoch, kind, state, apply
         )
         VALUES (
            $1, $2,
            (SELECT COALESCE(MAX(market_seq), 0) + 1 FROM market_seq
             WHERE venue_id = $1 AND market_id = $2),
            $3, $4, $5, $6, $7
         )
         RETURNING market_seq",
    )
    .bind(venue::id())
    .bind(&row.market_id)
    .bind(command_id)
    .bind(epoch)
    .bind(&row.kind)
    .bind(&row.state)
    .bind(&row.apply)
    .fetch_one(&mut **tx)
    .await?;
    Ok(seq)
}

pub async fn max_pointers(db: &crate::db::Db) -> Result<HashMap<String, i64>, ExchangeError> {
    let rows = sqlx::query(
        "SELECT market_id, MAX(market_seq) AS market_seq
         FROM market_seq WHERE venue_id = $1 GROUP BY market_id",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let mut out = HashMap::new();
    for row in rows {
        let market: String = row.get("market_id");
        let seq: i64 = row.get("market_seq");
        out.insert(market, seq);
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
struct ApplyDoc {
    #[serde(default)]
    maker_fills: Vec<MakerFill>,
    rest: Option<RestOrder>,
    #[serde(default)]
    remove_order_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
struct MakerFill {
    order_id: Uuid,
    fill_size: String,
    quote_locked: String,
}

#[derive(Debug, Deserialize)]
struct RestOrder {
    id: Uuid,
    account_id: Uuid,
    command_id: Uuid,
    market_id: String,
    price: String,
    size: String,
    side: Side,
    order_type: OrderType,
    status: OrderStatus,
    filled_size: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    quote_locked: String,
    lock_price: String,
}

pub fn contiguous(pointer: i64, seqs: &[i64]) -> bool {
    seqs.iter()
        .enumerate()
        .all(|(index, seq)| *seq == pointer + index as i64 + 1)
}

/// Apply committed rows after `pointers`. A hole, or a loop still behind the
/// tip after 5 seconds, returns false and leaves the book cleared.
pub async fn apply_after(
    db: &crate::db::Db,
    books: &mut Orderbooks,
    pointers: &mut HashMap<String, i64>,
) -> Result<bool, ExchangeError> {
    let started = Instant::now();
    let mut markets: Vec<String> = pointers.keys().cloned().collect();
    let listed = sqlx::query("SELECT DISTINCT market_id FROM market_seq WHERE venue_id = $1")
        .bind(venue::id())
        .fetch_all(&db.postgres)
        .await?;
    for row in listed {
        let market: String = row.get("market_id");
        if !markets.iter().any(|have| have == &market) {
            markets.push(market);
        }
    }
    for market in markets {
        let pointer = pointers.get(&market).copied().unwrap_or(0);
        let rows = sqlx::query(
            "SELECT market_seq, kind, state, apply
             FROM market_seq
             WHERE venue_id = $1 AND market_id = $2 AND market_seq > $3
             ORDER BY market_seq",
        )
        .bind(venue::id())
        .bind(&market)
        .bind(pointer)
        .fetch_all(&db.postgres)
        .await?;
        if rows.is_empty() {
            continue;
        }
        let seqs: Vec<i64> = rows.iter().map(|row| row.get("market_seq")).collect();
        let last = *seqs.last().unwrap_or(&pointer);
        if !contiguous(pointer, &seqs) {
            return Ok(false);
        }
        for row in &rows {
            if started.elapsed() > std::time::Duration::from_secs(5) {
                let seq: i64 = row.get("market_seq");
                if seq < last {
                    return Ok(false);
                }
            }
            let kind: String = row.get("kind");
            let state: String = row.get("state");
            let apply: Value = row.get("apply");
            let seq: i64 = row.get("market_seq");
            apply_one(books, &market, &kind, &state, &apply)?;
            pointers.insert(market.clone(), seq);
        }
    }
    Ok(true)
}

fn apply_one(
    books: &mut Orderbooks,
    market: &str,
    kind: &str,
    state: &str,
    apply: &Value,
) -> Result<(), ExchangeError> {
    if state == "rejected" || apply.as_object().is_none_or(|object| object.is_empty()) {
        return Ok(());
    }
    let doc: ApplyDoc =
        serde_json::from_value(apply.clone()).map_err(|error| ExchangeError::InvalidParameter {
            message: error.to_string(),
        })?;
    if state == "rejected"
        || (doc.maker_fills.is_empty() && doc.rest.is_none() && doc.remove_order_ids.is_empty())
    {
        return Ok(());
    }
    let book = books.get_or_create(market);
    if kind == "place" && state == "committed" {
        for fill in &doc.maker_fills {
            let fill_size = parse_atoms(&fill.fill_size)?;
            let quote_locked = parse_atoms(&fill.quote_locked)?;
            book.apply_maker_fill(fill.order_id, fill_size, quote_locked);
        }
        if let Some(rest) = doc.rest {
            book.add_order(rest_order(rest)?);
        }
        return Ok(());
    }
    if (kind == "cancel" || kind == "cancel_all") && state == "committed" {
        for id in doc.remove_order_ids {
            book.remove_order(id);
        }
    }
    Ok(())
}

fn rest_order(rest: RestOrder) -> Result<Order, ExchangeError> {
    Ok(Order {
        id: rest.id,
        account_id: rest.account_id,
        command_id: rest.command_id,
        market_id: rest.market_id,
        price: parse_atoms(&rest.price)?,
        size: parse_atoms(&rest.size)?,
        side: rest.side,
        order_type: rest.order_type,
        status: rest.status,
        filled_size: parse_atoms(&rest.filled_size)?,
        created_at: rest.created_at,
        updated_at: rest.updated_at,
        quote_locked: parse_atoms(&rest.quote_locked)?,
        lock_price: parse_atoms(&rest.lock_price)?,
        match_keys: Vec::new(),
    })
}

fn parse_atoms(value: &str) -> Result<u128, ExchangeError> {
    value.parse().map_err(|_| ExchangeError::InvalidParameter {
        message: "apply amount is not an integer".into(),
    })
}

pub async fn publish_after_commit(body: Value, fail: bool) {
    if fail {
        crate::metrics::inc_bus_publish_error();
        return;
    }
    if crate::engine::bus::publish(&body).await.is_err() {
        crate::metrics::inc_bus_publish_error();
    }
}
