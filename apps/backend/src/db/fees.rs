use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::{ExchangeError, Result};
use crate::models::domain::Market;
use crate::venue;

const FEE_SCHEDULE_COLUMNS: &str =
    "id, venue_id, market_id, maker_fee_bps, taker_fee_bps, vat_bps, \
     announced_at, effective_at, opening, created_by, created_at";

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct FeeSchedule {
    pub id: Uuid,
    pub venue_id: String,
    pub market_id: Option<String>,
    pub maker_fee_bps: i32,
    pub taker_fee_bps: i32,
    pub vat_bps: i32,
    pub announced_at: DateTime<Utc>,
    pub effective_at: DateTime<Utc>,
    pub opening: bool,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NewFeeSchedule {
    pub venue_id: String,
    pub market_id: Option<String>,
    pub maker_fee_bps: i32,
    pub taker_fee_bps: i32,
    pub vat_bps: i32,
    pub announced_at: DateTime<Utc>,
    pub effective_at: DateTime<Utc>,
    pub opening: bool,
    pub created_by: Uuid,
}

/// Rates charged on a slice. `schedule_id` is null only on `internal` without a schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeeRates {
    pub schedule_id: Option<Uuid>,
    pub maker_fee_bps: i32,
    pub taker_fee_bps: i32,
    pub vat_bps: i32,
}

impl From<&FeeSchedule> for FeeRates {
    fn from(schedule: &FeeSchedule) -> Self {
        Self {
            schedule_id: Some(schedule.id),
            maker_fee_bps: schedule.maker_fee_bps,
            taker_fee_bps: schedule.taker_fee_bps,
            vat_bps: schedule.vat_bps,
        }
    }
}

impl Db {
    /// The market's own row with the latest `effective_at <= at`, else the venue-wide row by the
    /// same rule. Nothing in force is `Ok(None)` on `internal` and `FEE_SCHEDULE_MISSING` on `vn`.
    pub async fn effective_fee_schedule(
        &self,
        venue_id: &str,
        market_id: &str,
        at: DateTime<Utc>,
    ) -> Result<Option<FeeSchedule>> {
        let row = sqlx::query_as::<_, FeeSchedule>(&format!(
            r#"
            SELECT {FEE_SCHEDULE_COLUMNS}
            FROM fee_schedules
            WHERE venue_id = $1
              AND (market_id = $2 OR market_id IS NULL)
              AND effective_at <= $3
            ORDER BY (market_id IS NULL), effective_at DESC, created_at DESC
            LIMIT 1
            "#
        ))
        .bind(venue_id)
        .bind(market_id)
        .bind(at)
        .fetch_optional(&self.postgres)
        .await?;
        if row.is_none() && venue_id == venue::VN {
            return Err(ExchangeError::FeeScheduleMissing);
        }
        Ok(row)
    }

    /// Venue-wide schedule in force at `at`, for `GET /api/fees` without a market.
    pub async fn effective_venue_fee_schedule(
        &self,
        venue_id: &str,
        at: DateTime<Utc>,
    ) -> Result<Option<FeeSchedule>> {
        let row = sqlx::query_as::<_, FeeSchedule>(&format!(
            r#"
            SELECT {FEE_SCHEDULE_COLUMNS}
            FROM fee_schedules
            WHERE venue_id = $1 AND market_id IS NULL AND effective_at <= $2
            ORDER BY effective_at DESC, created_at DESC
            LIMIT 1
            "#
        ))
        .bind(venue_id)
        .bind(at)
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row)
    }

    /// Schedule rates when one is in force, else the `markets` columns on `internal`.
    pub async fn fee_rates(&self, market: &Market, at: DateTime<Utc>) -> Result<FeeRates> {
        Ok(
            match self
                .effective_fee_schedule(&market.venue_id, &market.id, at)
                .await?
            {
                Some(schedule) => FeeRates::from(&schedule),
                None => FeeRates {
                    schedule_id: None,
                    maker_fee_bps: market.maker_fee_bps,
                    taker_fee_bps: market.taker_fee_bps,
                    vat_bps: 0,
                },
            },
        )
    }

    /// Every market and venue-wide row with `effective_at < end`, oldest first. Backtests pick
    /// the row in force at each candle by the `effective_fee_schedule` rule.
    pub async fn fee_schedules_until(
        &self,
        venue_id: &str,
        market_id: &str,
        end: DateTime<Utc>,
    ) -> Result<Vec<FeeSchedule>> {
        let rows = sqlx::query_as::<_, FeeSchedule>(&format!(
            r#"
            SELECT {FEE_SCHEDULE_COLUMNS}
            FROM fee_schedules
            WHERE venue_id = $1
              AND (market_id = $2 OR market_id IS NULL)
              AND effective_at < $3
            ORDER BY effective_at, created_at
            "#
        ))
        .bind(venue_id)
        .bind(market_id)
        .bind(end)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    /// Announced rows not yet in force, for the market and the whole venue.
    /// `market_id = None` lists only venue-wide rows.
    pub async fn list_upcoming_fee_schedules(
        &self,
        venue_id: &str,
        market_id: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<Vec<FeeSchedule>> {
        let rows = sqlx::query_as::<_, FeeSchedule>(&format!(
            r#"
            SELECT {FEE_SCHEDULE_COLUMNS}
            FROM fee_schedules
            WHERE venue_id = $1
              AND (market_id IS NULL OR market_id = $2)
              AND announced_at <= $3
              AND effective_at > $3
            ORDER BY effective_at, created_at
            "#
        ))
        .bind(venue_id)
        .bind(market_id)
        .bind(now)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    /// Insert-only. The 30-day notice, the single opening row and bps ranges are database checks.
    pub async fn insert_fee_schedule(&self, schedule: &NewFeeSchedule) -> Result<FeeSchedule> {
        let row = sqlx::query_as::<_, FeeSchedule>(&format!(
            r#"
            INSERT INTO fee_schedules (
                venue_id, market_id, maker_fee_bps, taker_fee_bps, vat_bps,
                announced_at, effective_at, opening, created_by
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING {FEE_SCHEDULE_COLUMNS}
            "#
        ))
        .bind(&schedule.venue_id)
        .bind(schedule.market_id.as_deref())
        .bind(schedule.maker_fee_bps)
        .bind(schedule.taker_fee_bps)
        .bind(schedule.vat_bps)
        .bind(schedule.announced_at)
        .bind(schedule.effective_at)
        .bind(schedule.opening)
        .bind(schedule.created_by)
        .fetch_one(&self.postgres)
        .await?;
        Ok(row)
    }

    /// `orders.fee_schedule_id` follows the latest slice of each order.
    pub async fn set_orders_fee_schedule_tx(
        tx: &mut Transaction<'_, Postgres>,
        order_ids: &[Uuid],
        schedule_id: Uuid,
    ) -> Result<()> {
        if order_ids.is_empty() {
            return Ok(());
        }
        sqlx::query("UPDATE orders SET fee_schedule_id = $1 WHERE id = ANY($2)")
            .bind(schedule_id)
            .bind(order_ids)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }
}
