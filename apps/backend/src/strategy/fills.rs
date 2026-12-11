//! Realized `user_bot_pnl` rows for fills the scheduler has observed.
//! Buys store base after the base fee. Sells store quote fee and tax, then FIFO close.

use chrono::{DateTime, Utc};
use sqlx::Row;
use uuid::Uuid;

use crate::db::bots::BotRecord;
use crate::db::Db;
use crate::engine::pnl::{assign_closed_pnl, PnlSlice};
use crate::errors::{ExchangeError, Result};
use crate::models::domain::Side;

struct StoredSlice {
    slice: PnlSlice,
    trade_id: Uuid,
}

struct ObservedFill {
    trade_id: Uuid,
    at: DateTime<Utc>,
    base_amount: u128,
    quote_amount: u128,
    fee_quote: u128,
    tax_quote: u128,
    side: Side,
}

pub async fn record_new_fills(db: &Db, bot: &BotRecord, order_id: Uuid) -> Result<()> {
    let fills = observed_fills(db, bot, order_id).await?;
    if fills.is_empty() {
        return Ok(());
    }
    let mut stored = load_slices(db, bot.account_id).await?;
    let known: std::collections::HashSet<Uuid> = stored.iter().map(|row| row.trade_id).collect();
    for fill in fills {
        if known.contains(&fill.trade_id) {
            continue;
        }
        let id = Uuid::new_v4();
        stored.push(StoredSlice {
            trade_id: fill.trade_id,
            slice: PnlSlice {
                id,
                side: fill.side,
                base_amount: fill.base_amount,
                quote_amount: fill.quote_amount,
                fee_quote: fill.fee_quote,
                tax_quote: fill.tax_quote,
                at: fill.at,
            },
        });
        let closed = assign_closed_pnl(
            &stored
                .iter()
                .map(|row| row.slice.clone())
                .collect::<Vec<_>>(),
        )?;
        let pnl = *closed
            .last()
            .ok_or_else(|| ExchangeError::InvalidParameter {
                message: "pnl result was empty".to_string(),
            })?;
        sqlx::query(
            "INSERT INTO user_bot_pnl (
                id, account_id, bot_id, trade_id, side, base_amount, quote_amount,
                fee_quote, tax_quote, closed_quote_pnl, at
            ) VALUES (
                $1, $2, $3, $4, $5, $6::numeric, $7::numeric, $8::numeric, $9::numeric, $10::numeric, $11
            )",
        )
        .bind(id)
        .bind(bot.account_id)
        .bind(bot.id)
        .bind(fill.trade_id)
        .bind(fill.side.to_string())
        .bind(fill.base_amount.to_string())
        .bind(fill.quote_amount.to_string())
        .bind(fill.fee_quote.to_string())
        .bind(fill.tax_quote.to_string())
        .bind(pnl.to_string())
        .bind(fill.at)
        .execute(&db.postgres)
        .await?;
    }
    Ok(())
}

pub async fn base_on_order(db: &Db, bot_id: Uuid, order_id: Uuid, buyer: bool) -> Result<u128> {
    let column = if buyer {
        "t.buyer_order_id"
    } else {
        "t.seller_order_id"
    };
    let text: String = sqlx::query_scalar(&format!(
        "SELECT COALESCE(SUM(p.base_amount), 0)::text \
         FROM user_bot_pnl p \
         JOIN trades t ON t.id = p.trade_id \
         WHERE p.bot_id = $1 AND {column} = $2"
    ))
    .bind(bot_id)
    .bind(order_id)
    .fetch_one(&db.postgres)
    .await?;
    parse_u128(text)
}

pub async fn quote_on_order(db: &Db, bot_id: Uuid, order_id: Uuid) -> Result<u128> {
    let text: String = sqlx::query_scalar(
        "SELECT COALESCE(SUM(p.quote_amount), 0)::text \
         FROM user_bot_pnl p \
         JOIN trades t ON t.id = p.trade_id \
         WHERE p.bot_id = $1 AND (t.buyer_order_id = $2 OR t.seller_order_id = $2)",
    )
    .bind(bot_id)
    .bind(order_id)
    .fetch_one(&db.postgres)
    .await?;
    parse_u128(text)
}

async fn observed_fills(db: &Db, bot: &BotRecord, order_id: Uuid) -> Result<Vec<ObservedFill>> {
    let rows = sqlx::query(
        "SELECT id, size::text AS size, quote_amount::text AS quote_amount, \
                buyer_fee::text AS buyer_fee, buyer_vat::text AS buyer_vat, \
                seller_fee::text AS seller_fee, seller_vat::text AS seller_vat, \
                tax_amount::text AS tax_amount, timestamp, \
                buyer_account_id, seller_account_id \
         FROM trades \
         WHERE buyer_order_id = $1 OR seller_order_id = $1 \
         ORDER BY timestamp ASC, id ASC",
    )
    .bind(order_id)
    .fetch_all(&db.postgres)
    .await?;
    let mut fills = Vec::new();
    for row in rows {
        let buyer: Uuid = row.try_get("buyer_account_id")?;
        let seller: Uuid = row.try_get("seller_account_id")?;
        let size = parse_u128(row.try_get("size")?)?;
        let quote = parse_u128(row.try_get("quote_amount")?)?;
        let buyer_fee = parse_u128(row.try_get("buyer_fee")?)?;
        let buyer_vat = parse_u128(row.try_get("buyer_vat")?)?;
        let seller_fee = parse_u128(row.try_get("seller_fee")?)?;
        let seller_vat = parse_u128(row.try_get("seller_vat")?)?;
        let tax = parse_u128(row.try_get("tax_amount")?)?;
        let (side, base_amount, fee_quote, tax_quote) = if buyer == bot.account_id {
            let base = size
                .checked_sub(buyer_fee)
                .and_then(|rest| rest.checked_sub(buyer_vat))
                .ok_or_else(|| ExchangeError::InvalidParameter {
                    message: "buyer fee exceeds the fill".to_string(),
                })?;
            (Side::Buy, base, 0, 0)
        } else if seller == bot.account_id {
            let fee_quote = seller_fee.checked_add(seller_vat).ok_or_else(|| {
                ExchangeError::InvalidParameter {
                    message: "seller fee overflow".to_string(),
                }
            })?;
            (Side::Sell, size, fee_quote, tax)
        } else {
            continue;
        };
        fills.push(ObservedFill {
            trade_id: row.try_get("id")?,
            at: row.try_get("timestamp")?,
            base_amount,
            quote_amount: quote,
            fee_quote,
            tax_quote,
            side,
        });
    }
    Ok(fills)
}

async fn load_slices(db: &Db, account_id: Uuid) -> Result<Vec<StoredSlice>> {
    let rows = sqlx::query(
        "SELECT id, trade_id, side, base_amount::text AS base_amount, \
                quote_amount::text AS quote_amount, fee_quote::text AS fee_quote, \
                tax_quote::text AS tax_quote, at \
         FROM user_bot_pnl WHERE account_id = $1 ORDER BY at ASC, id ASC",
    )
    .bind(account_id)
    .fetch_all(&db.postgres)
    .await?;
    let mut stored = Vec::with_capacity(rows.len());
    for row in rows {
        let side = match row.try_get::<String, _>("side")?.as_str() {
            "buy" => Side::Buy,
            "sell" => Side::Sell,
            _ => {
                return Err(ExchangeError::InvalidParameter {
                    message: "pnl side is invalid".to_string(),
                })
            }
        };
        stored.push(StoredSlice {
            trade_id: row.try_get("trade_id")?,
            slice: PnlSlice {
                id: row.try_get("id")?,
                side,
                base_amount: parse_u128(row.try_get("base_amount")?)?,
                quote_amount: parse_u128(row.try_get("quote_amount")?)?,
                fee_quote: parse_u128(row.try_get("fee_quote")?)?,
                tax_quote: parse_u128(row.try_get("tax_quote")?)?,
                at: row.try_get("at")?,
            },
        });
    }
    Ok(stored)
}

fn parse_u128(text: String) -> Result<u128> {
    text.parse().map_err(|_| ExchangeError::InvalidParameter {
        message: "stored integer is not a u128".to_string(),
    })
}
