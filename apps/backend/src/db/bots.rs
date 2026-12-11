//! Customer grid and DCA rows. Events are insert-only.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::Row;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::domain::Order;

#[derive(Clone, Debug)]
pub struct BotRecord {
    pub id: Uuid,
    pub account_id: Uuid,
    pub venue_id: String,
    pub market_id: String,
    pub kind: String,
    pub status: String,
    pub config: Value,
    pub max_quote_locked: Option<u128>,
    pub risk_ack_at: Option<DateTime<Utc>>,
    pub generation: i32,
    pub base_bought: u128,
    pub base_sold: u128,
    pub quote_spent: u128,
    pub halt_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Clone, Debug)]
pub struct LevelRecord {
    pub level_index: i32,
    pub price: u128,
    pub cycle: i32,
    pub buy_status: String,
    pub sell_status: String,
    pub buy_command_id: Option<Uuid>,
    pub sell_command_id: Option<Uuid>,
    pub buy_order_id: Option<Uuid>,
    pub sell_order_id: Option<Uuid>,
}

#[derive(Clone, Debug)]
pub struct SliceRecord {
    pub slice_index: i32,
    pub due_at: DateTime<Utc>,
    pub command_id: Option<Uuid>,
    pub order_id: Option<Uuid>,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct BotEvent {
    pub kind: String,
    pub detail: Value,
    pub at: DateTime<Utc>,
}

fn parse_u128(text: String) -> Result<u128> {
    text.parse().map_err(|_| ExchangeError::InvalidParameter {
        message: "stored integer is not a u128".to_string(),
    })
}

fn bot_from_row(row: &sqlx::postgres::PgRow) -> Result<BotRecord> {
    let locked: Option<String> = row.try_get("max_quote_locked")?;
    Ok(BotRecord {
        id: row.try_get("id")?,
        account_id: row.try_get("account_id")?,
        venue_id: row.try_get("venue_id")?,
        market_id: row.try_get("market_id")?,
        kind: row.try_get("kind")?,
        status: row.try_get("status")?,
        config: row.try_get("config")?,
        max_quote_locked: locked.map(parse_u128).transpose()?,
        risk_ack_at: row.try_get("risk_ack_at")?,
        generation: row.try_get("generation")?,
        base_bought: parse_u128(row.try_get("base_bought")?)?,
        base_sold: parse_u128(row.try_get("base_sold")?)?,
        quote_spent: parse_u128(row.try_get("quote_spent")?)?,
        halt_reason: row.try_get("halt_reason")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

const BOT_COLUMNS: &str = "\
    id, account_id, venue_id, market_id, kind, status, config, \
    max_quote_locked::text AS max_quote_locked, risk_ack_at, generation, \
    base_bought::text AS base_bought, base_sold::text AS base_sold, \
    quote_spent::text AS quote_spent, halt_reason, created_at, updated_at";

impl Db {
    pub async fn insert_user_bot(
        &self,
        id: Uuid,
        account_id: Uuid,
        venue_id: &str,
        market_id: &str,
        kind: &str,
        config: &Value,
        max_quote_locked: u128,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO user_bots (
                id, account_id, venue_id, market_id, kind, status, config, max_quote_locked
            ) VALUES ($1, $2, $3, $4, $5, 'draft', $6, $7::numeric)",
        )
        .bind(id)
        .bind(account_id)
        .bind(venue_id)
        .bind(market_id)
        .bind(kind)
        .bind(config)
        .bind(max_quote_locked.to_string())
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn user_bot(&self, id: Uuid) -> Result<Option<BotRecord>> {
        let row = sqlx::query(&format!(
            "SELECT {BOT_COLUMNS} FROM user_bots WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(&self.postgres)
        .await?;
        row.as_ref().map(bot_from_row).transpose()
    }

    /// Missing and someone else's bot are both absent.
    pub async fn user_bot_for_account(&self, id: Uuid, account_id: Uuid) -> Result<BotRecord> {
        match self.user_bot(id).await? {
            Some(bot) if bot.account_id == account_id => Ok(bot),
            _ => Err(ExchangeError::BotNotFound),
        }
    }

    pub async fn list_user_bots(&self, account_id: Uuid, venue_id: &str) -> Result<Vec<BotRecord>> {
        let rows = sqlx::query(&format!(
            "SELECT {BOT_COLUMNS} FROM user_bots \
             WHERE account_id = $1 AND venue_id = $2 \
             ORDER BY created_at ASC, id ASC"
        ))
        .bind(account_id)
        .bind(venue_id)
        .fetch_all(&self.postgres)
        .await?;
        rows.iter().map(bot_from_row).collect()
    }

    pub async fn list_live_user_bots(&self, venue_id: &str) -> Result<Vec<BotRecord>> {
        let rows = sqlx::query(&format!(
            "SELECT {BOT_COLUMNS} FROM user_bots \
             WHERE venue_id = $1 AND status IN ('running', 'paused') \
             ORDER BY created_at ASC, id ASC"
        ))
        .bind(venue_id)
        .fetch_all(&self.postgres)
        .await?;
        rows.iter().map(bot_from_row).collect()
    }

    pub async fn mark_bot_running(&self, id: Uuid, max_quote_locked: u128) -> Result<()> {
        sqlx::query(
            "UPDATE user_bots \
             SET status = 'running', max_quote_locked = $2::numeric, \
                 risk_ack_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(id)
        .bind(max_quote_locked.to_string())
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn set_bot_status(
        &self,
        id: Uuid,
        status: &str,
        halt_reason: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE user_bots \
             SET status = $2, halt_reason = $3, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(id)
        .bind(status)
        .bind(halt_reason)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    /// Pause or resume. Returns the generation after the increment.
    pub async fn bump_bot_generation(&self, id: Uuid, status: &str) -> Result<i32> {
        let generation: i32 = sqlx::query_scalar(
            "UPDATE user_bots \
             SET generation = generation + 1, status = $2, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1 \
             RETURNING generation",
        )
        .bind(id)
        .bind(status)
        .fetch_one(&self.postgres)
        .await?;
        Ok(generation)
    }

    pub async fn add_bot_base_bought(&self, id: Uuid, amount: u128) -> Result<()> {
        sqlx::query(
            "UPDATE user_bots \
             SET base_bought = base_bought + $2::numeric, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(id)
        .bind(amount.to_string())
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn add_bot_base_sold(&self, id: Uuid, amount: u128) -> Result<()> {
        sqlx::query(
            "UPDATE user_bots \
             SET base_sold = base_sold + $2::numeric, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(id)
        .bind(amount.to_string())
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    /// One transition from an open buy to filled, with the base received on that order.
    pub async fn settle_buy_fill(
        &self,
        bot_id: Uuid,
        level_index: i32,
        base_received: u128,
    ) -> Result<bool> {
        let mut tx = self.postgres.begin().await?;
        let updated = sqlx::query(
            "UPDATE user_bot_levels SET buy_status = 'filled' \
             WHERE bot_id = $1 AND level_index = $2 AND buy_status = 'open'",
        )
        .bind(bot_id)
        .bind(level_index)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            tx.rollback().await?;
            return Ok(false);
        }
        sqlx::query(
            "UPDATE user_bots \
             SET base_bought = base_bought + $2::numeric, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(bot_id)
        .bind(base_received.to_string())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// One transition from an open sell to idle. `origin_level` is the buy level whose cycle advances.
    pub async fn settle_sell_fill(
        &self,
        bot_id: Uuid,
        sell_level: i32,
        origin_level: Option<i32>,
        base_sold: u128,
    ) -> Result<bool> {
        let mut tx = self.postgres.begin().await?;
        let updated = sqlx::query(
            "UPDATE user_bot_levels \
             SET sell_status = 'idle', sell_command_id = NULL, sell_order_id = NULL \
             WHERE bot_id = $1 AND level_index = $2 AND sell_status = 'open'",
        )
        .bind(bot_id)
        .bind(sell_level)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            tx.rollback().await?;
            return Ok(false);
        }
        sqlx::query(
            "UPDATE user_bots \
             SET base_sold = base_sold + $2::numeric, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(bot_id)
        .bind(base_sold.to_string())
        .execute(&mut *tx)
        .await?;
        if let Some(origin) = origin_level {
            sqlx::query(
                "UPDATE user_bot_levels SET cycle = cycle + 1 \
                 WHERE bot_id = $1 AND level_index = $2",
            )
            .bind(bot_id)
            .bind(origin)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub async fn settle_slice(
        &self,
        bot_id: Uuid,
        slice_index: i32,
        status: &str,
        quote_delta: u128,
    ) -> Result<bool> {
        let mut tx = self.postgres.begin().await?;
        let updated = sqlx::query(
            "UPDATE user_bot_slices SET status = $3 \
             WHERE bot_id = $1 AND slice_index = $2 AND status = 'open'",
        )
        .bind(bot_id)
        .bind(slice_index)
        .bind(status)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            tx.rollback().await?;
            return Ok(false);
        }
        if quote_delta > 0 {
            sqlx::query(
                "UPDATE user_bots \
                 SET quote_spent = quote_spent + $2::numeric, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = $1",
            )
            .bind(bot_id)
            .bind(quote_delta.to_string())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub async fn add_bot_quote_spent(&self, id: Uuid, amount: u128) -> Result<()> {
        sqlx::query(
            "UPDATE user_bots \
             SET quote_spent = quote_spent + $2::numeric, updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(id)
        .bind(amount.to_string())
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn user_bots_enabled(&self, venue_id: &str) -> Result<bool> {
        let enabled: Option<bool> =
            sqlx::query_scalar("SELECT user_bots_enabled FROM venue_controls WHERE venue_id = $1")
                .bind(venue_id)
                .fetch_optional(&self.postgres)
                .await?;
        Ok(enabled.unwrap_or(false))
    }

    pub async fn insert_bot_level(&self, bot_id: Uuid, level: &LevelRecord) -> Result<()> {
        sqlx::query(
            "INSERT INTO user_bot_levels (
                bot_id, level_index, price, cycle, buy_status, sell_status,
                buy_command_id, sell_command_id, buy_order_id, sell_order_id
            ) VALUES (
                $1, $2, $3::numeric, $4, $5, $6, $7, $8, $9, $10
            )",
        )
        .bind(bot_id)
        .bind(level.level_index)
        .bind(level.price.to_string())
        .bind(level.cycle)
        .bind(&level.buy_status)
        .bind(&level.sell_status)
        .bind(level.buy_command_id)
        .bind(level.sell_command_id)
        .bind(level.buy_order_id)
        .bind(level.sell_order_id)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn list_bot_levels(&self, bot_id: Uuid) -> Result<Vec<LevelRecord>> {
        let rows = sqlx::query(
            "SELECT level_index, price::text AS price, cycle, buy_status, sell_status, \
                    buy_command_id, sell_command_id, buy_order_id, sell_order_id \
             FROM user_bot_levels WHERE bot_id = $1 ORDER BY level_index ASC",
        )
        .bind(bot_id)
        .fetch_all(&self.postgres)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(LevelRecord {
                    level_index: row.try_get("level_index")?,
                    price: parse_u128(row.try_get("price")?)?,
                    cycle: row.try_get("cycle")?,
                    buy_status: row.try_get("buy_status")?,
                    sell_status: row.try_get("sell_status")?,
                    buy_command_id: row.try_get("buy_command_id")?,
                    sell_command_id: row.try_get("sell_command_id")?,
                    buy_order_id: row.try_get("buy_order_id")?,
                    sell_order_id: row.try_get("sell_order_id")?,
                })
            })
            .collect()
    }

    pub async fn save_bot_level(&self, bot_id: Uuid, level: &LevelRecord) -> Result<()> {
        sqlx::query(
            "UPDATE user_bot_levels SET \
                price = $3::numeric, cycle = $4, buy_status = $5, sell_status = $6, \
                buy_command_id = $7, sell_command_id = $8, buy_order_id = $9, sell_order_id = $10 \
             WHERE bot_id = $1 AND level_index = $2",
        )
        .bind(bot_id)
        .bind(level.level_index)
        .bind(level.price.to_string())
        .bind(level.cycle)
        .bind(&level.buy_status)
        .bind(&level.sell_status)
        .bind(level.buy_command_id)
        .bind(level.sell_command_id)
        .bind(level.buy_order_id)
        .bind(level.sell_order_id)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn insert_bot_slice(&self, bot_id: Uuid, slice: &SliceRecord) -> Result<()> {
        sqlx::query(
            "INSERT INTO user_bot_slices (bot_id, slice_index, due_at, command_id, order_id, status) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(bot_id)
        .bind(slice.slice_index)
        .bind(slice.due_at)
        .bind(slice.command_id)
        .bind(slice.order_id)
        .bind(&slice.status)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn list_bot_slices(&self, bot_id: Uuid) -> Result<Vec<SliceRecord>> {
        let rows = sqlx::query(
            "SELECT slice_index, due_at, command_id, order_id, status \
             FROM user_bot_slices WHERE bot_id = $1 ORDER BY slice_index ASC",
        )
        .bind(bot_id)
        .fetch_all(&self.postgres)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(SliceRecord {
                    slice_index: row.try_get("slice_index")?,
                    due_at: row.try_get("due_at")?,
                    command_id: row.try_get("command_id")?,
                    order_id: row.try_get("order_id")?,
                    status: row.try_get("status")?,
                })
            })
            .collect()
    }

    pub async fn save_bot_slice(&self, bot_id: Uuid, slice: &SliceRecord) -> Result<()> {
        sqlx::query(
            "UPDATE user_bot_slices SET due_at = $3, command_id = $4, order_id = $5, status = $6 \
             WHERE bot_id = $1 AND slice_index = $2",
        )
        .bind(bot_id)
        .bind(slice.slice_index)
        .bind(slice.due_at)
        .bind(slice.command_id)
        .bind(slice.order_id)
        .bind(&slice.status)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    pub async fn insert_bot_event(&self, bot_id: Uuid, kind: &str, detail: &Value) -> Result<()> {
        sqlx::query("INSERT INTO user_bot_events (bot_id, kind, detail) VALUES ($1, $2, $3)")
            .bind(bot_id)
            .bind(kind)
            .bind(detail)
            .execute(&self.postgres)
            .await?;
        Ok(())
    }

    pub async fn latest_bot_event(&self, bot_id: Uuid) -> Result<Option<BotEvent>> {
        let row = sqlx::query(
            "SELECT kind, detail, at FROM user_bot_events \
             WHERE bot_id = $1 ORDER BY at DESC, ctid DESC LIMIT 1",
        )
        .bind(bot_id)
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row.map(|row| BotEvent {
            kind: row.get("kind"),
            detail: row.get("detail"),
            at: row.get("at"),
        }))
    }

    pub async fn latest_bot_event_kind(&self, bot_id: Uuid, kind: &str) -> Result<Option<Value>> {
        let detail: Option<Value> = sqlx::query_scalar(
            "SELECT detail FROM user_bot_events \
             WHERE bot_id = $1 AND kind = $2 ORDER BY at DESC, ctid DESC LIMIT 1",
        )
        .bind(bot_id)
        .bind(kind)
        .fetch_optional(&self.postgres)
        .await?;
        Ok(detail)
    }

    pub async fn bot_fees_quote(&self, bot_id: Uuid) -> Result<u128> {
        let text: String = sqlx::query_scalar(
            "SELECT COALESCE(SUM(fee_quote), 0)::text FROM user_bot_pnl WHERE bot_id = $1",
        )
        .bind(bot_id)
        .fetch_one(&self.postgres)
        .await?;
        parse_u128(text)
    }

    pub async fn open_user_bot_orders(&self, account_id: Uuid) -> Result<Vec<Uuid>> {
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM orders \
             WHERE account_id = $1 AND source = 'user_bot' \
               AND status IN ('pending', 'partially_filled') \
             ORDER BY created_at ASC, id ASC",
        )
        .bind(account_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(ids)
    }

    pub async fn order_id_for_command(&self, command_id: Uuid) -> Result<Option<Uuid>> {
        let id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM orders WHERE command_id = $1")
            .bind(command_id)
            .fetch_optional(&self.postgres)
            .await?;
        Ok(id)
    }

    pub async fn find_order_by_command(&self, command_id: Uuid) -> Result<Option<Order>> {
        let Some(id) = self.order_id_for_command(command_id).await? else {
            return Ok(None);
        };
        self.find_order(id).await
    }
}
