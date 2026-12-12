//! Read-only staff views: the parameter row in force, and book statistics.
//! Changing a parameter is a new row through the existing two-person doors. This module does not write.

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use sqlx::Row;

use crate::errors::{ExchangeError, Result};
use crate::ops::StaffSession;
use crate::venue;

use super::stats::since;

const PARAM_ROLES: &[&str] = &["legal", "reconciliation", "support", "compliance", "market"];
const STATS_ROLES: &[&str] = &["market", "legal", "compliance", "reconciliation", "support"];

fn allows(session: &StaffSession, roles: &[&str]) -> bool {
    roles
        .iter()
        .any(|role| session.roles.iter().any(|have| have == role))
}

fn has(session: &StaffSession, role: &str) -> bool {
    session.roles.iter().any(|have| have == role)
}

pub async fn parameters(db: &crate::db::Db, session: &StaffSession) -> Result<Value> {
    if !allows(session, PARAM_ROLES) {
        return Err(ExchangeError::RoleForbidden);
    }
    let mut body = Map::new();
    if has(session, "legal") || has(session, "reconciliation") {
        body.insert("tax".into(), tax_row(db).await?);
    }
    if has(session, "legal") || has(session, "support") {
        body.insert("complaints".into(), complaint_row(db).await?);
    }
    if has(session, "compliance") {
        body.insert("surveillance".into(), surveillance_row(db).await?);
        body.insert("travel_rule".into(), travel_row(db).await?);
    }
    if has(session, "market") {
        body.insert("risk_caps".into(), risk_row(db).await?);
        body.insert("markets".into(), Value::Array(market_rows(db).await?));
    }
    Ok(Value::Object(body))
}

pub async fn statistics(
    db: &crate::db::Db,
    session: &StaffSession,
    window: Option<&str>,
) -> Result<Value> {
    if !allows(session, STATS_ROLES) {
        return Err(ExchangeError::RoleForbidden);
    }
    let (label, start) = since(window)?;
    let totals = sqlx::query(&format!("SELECT {VENUE_FIGURES} {VENUE_WHERE}"))
        .bind(venue::id())
        .bind(start)
        .fetch_one(&db.postgres)
        .await?;
    let markets = sqlx::query(&format!(
        "SELECT t.market_id, {VENUE_FIGURES} {VENUE_WHERE} GROUP BY t.market_id ORDER BY SUM(t.quote_amount) DESC, t.market_id"
    ))
    .bind(venue::id())
    .bind(start)
    .fetch_all(&db.postgres)
    .await?;
    let open_orders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders o \
         JOIN markets m ON m.id = o.market_id \
         WHERE m.venue_id = $1 AND o.status IN ('pending', 'partially_filled')",
    )
    .bind(venue::id())
    .fetch_one(&db.postgres)
    .await?;
    let mut body = serde_json::json!({
        "window": label,
        "fills": totals.get::<i64, _>("fills"),
        "buys": totals.get::<i64, _>("buys"),
        "sells": totals.get::<i64, _>("sells"),
        "quote_volume": totals.get::<String, _>("quote_volume"),
        "fees": totals.get::<String, _>("fees"),
        "vat": totals.get::<String, _>("vat"),
        "tax": totals.get::<String, _>("tax"),
        "open_orders": open_orders,
        "markets": markets.iter().map(|row| serde_json::json!({
            "market_id": row.get::<String, _>("market_id"),
            "fills": row.get::<i64, _>("fills"),
            "buys": row.get::<i64, _>("buys"),
            "sells": row.get::<i64, _>("sells"),
            "quote_volume": row.get::<String, _>("quote_volume"),
            "fees": row.get::<String, _>("fees"),
            "vat": row.get::<String, _>("vat"),
            "tax": row.get::<String, _>("tax"),
        })).collect::<Vec<_>>(),
    });
    if has(session, "compliance") {
        let alerts: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM surveillance_alerts a WHERE venue_id = $1 AND NOT EXISTS (
                SELECT 1 FROM surveillance_dispositions d WHERE d.alert_id = a.id)",
        )
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
        body["alerts_open"] = serde_json::json!(alerts);
    }
    if has(session, "legal") || has(session, "support") {
        let complaints: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM complaints c WHERE venue_id = $1 AND NOT EXISTS (
                SELECT 1 FROM complaint_events e WHERE e.complaint_id = c.id AND e.kind = 'resolved')",
        )
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
        body["complaints_open"] = serde_json::json!(complaints);
    }
    Ok(body)
}

const VENUE_WHERE: &str = "\
FROM trades t \
JOIN markets m ON m.id = t.market_id \
WHERE m.venue_id = $1 \
  AND ($2::timestamptz IS NULL OR t.timestamp >= $2)";

const VENUE_FIGURES: &str = "\
COUNT(*)::bigint AS fills, \
COUNT(*) FILTER (WHERE t.side::text = 'buy')::bigint AS buys, \
COUNT(*) FILTER (WHERE t.side::text = 'sell')::bigint AS sells, \
COALESCE(SUM(t.quote_amount), 0)::text AS quote_volume, \
COALESCE(SUM(t.buyer_fee + t.seller_fee), 0)::text AS fees, \
COALESCE(SUM(t.buyer_vat + t.seller_vat), 0)::text AS vat, \
COALESCE(SUM(t.tax_amount), 0)::text AS tax";

async fn tax_row(db: &crate::db::Db) -> Result<Value> {
    let row = sqlx::query(
        "SELECT withholding_bps, rounding, effective_at FROM tax_parameters \
         WHERE venue_id = $1 AND effective_at <= NOW() ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    Ok(match row {
        None => Value::Null,
        Some(row) => serde_json::json!({
            "withholding_bps": row.get::<i32, _>("withholding_bps"),
            "rounding": row.get::<String, _>("rounding"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        }),
    })
}

async fn complaint_row(db: &crate::db::Db) -> Result<Value> {
    let row = sqlx::query(
        "SELECT deadline_days, effective_at FROM complaint_parameters \
         WHERE venue_id = $1 AND effective_at <= NOW() ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    Ok(match row {
        None => Value::Null,
        Some(row) => serde_json::json!({
            "deadline_days": row.get::<i32, _>("deadline_days"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        }),
    })
}

async fn surveillance_row(db: &crate::db::Db) -> Result<Value> {
    let row = sqlx::query(
        "SELECT enabled, wash_window_seconds, cancel_window_seconds, cancel_min_count, \
                cancel_ratio_bps, cancel_move_bps, push_window_seconds, push_min_prints, \
                push_max_print_quote::text AS push_max_print_quote, push_band_bps, \
                risky_window_seconds, shared_window_seconds, shared_min_accounts, \
                pass_window_seconds, pass_near_bps, scan_interval_seconds, \
                house_share_bps, house_window_seconds, effective_at \
         FROM surveillance_parameters \
         WHERE venue_id = $1 AND effective_at <= NOW() ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    Ok(match row {
        None => Value::Null,
        Some(row) => serde_json::json!({
            "enabled": row.get::<bool, _>("enabled"),
            "wash_window_seconds": row.get::<i32, _>("wash_window_seconds"),
            "cancel_window_seconds": row.get::<i32, _>("cancel_window_seconds"),
            "cancel_min_count": row.get::<i32, _>("cancel_min_count"),
            "cancel_ratio_bps": row.get::<i32, _>("cancel_ratio_bps"),
            "cancel_move_bps": row.get::<i32, _>("cancel_move_bps"),
            "push_window_seconds": row.get::<i32, _>("push_window_seconds"),
            "push_min_prints": row.get::<i32, _>("push_min_prints"),
            "push_max_print_quote": row.get::<String, _>("push_max_print_quote"),
            "push_band_bps": row.get::<i32, _>("push_band_bps"),
            "risky_window_seconds": row.get::<i32, _>("risky_window_seconds"),
            "shared_window_seconds": row.get::<i32, _>("shared_window_seconds"),
            "shared_min_accounts": row.get::<i32, _>("shared_min_accounts"),
            "pass_window_seconds": row.get::<i32, _>("pass_window_seconds"),
            "pass_near_bps": row.get::<i32, _>("pass_near_bps"),
            "scan_interval_seconds": row.get::<i32, _>("scan_interval_seconds"),
            "house_share_bps": row.get::<i32, _>("house_share_bps"),
            "house_window_seconds": row.get::<i32, _>("house_window_seconds"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        }),
    })
}

async fn travel_row(db: &crate::db::Db) -> Result<Value> {
    let row = sqlx::query(
        "SELECT travel_rule_usd_cents, effective_at FROM compliance_parameters \
         WHERE venue_id = $1 AND effective_at <= NOW() ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    Ok(match row {
        None => Value::Null,
        Some(row) => serde_json::json!({
            "travel_rule_usd_cents": row.get::<i32, _>("travel_rule_usd_cents"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        }),
    })
}

async fn risk_row(db: &crate::db::Db) -> Result<Value> {
    let row = sqlx::query(
        "SELECT max_order_quote::text AS max_order_quote, max_open_orders, max_orders_per_minute, \
                max_daily_loss_quote::text AS max_daily_loss_quote, price_band_bps, \
                api_read_per_10s, api_trade_per_10s, user_bots_enabled \
         FROM venue_risk_caps WHERE venue_id = $1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    Ok(match row {
        None => Value::Null,
        Some(row) => serde_json::json!({
            "max_order_quote": row.get::<String, _>("max_order_quote"),
            "max_open_orders": row.get::<i32, _>("max_open_orders"),
            "max_orders_per_minute": row.get::<i32, _>("max_orders_per_minute"),
            "max_daily_loss_quote": row.get::<String, _>("max_daily_loss_quote"),
            "price_band_bps": row.get::<i32, _>("price_band_bps"),
            "api_read_per_10s": row.get::<i32, _>("api_read_per_10s"),
            "api_trade_per_10s": row.get::<i32, _>("api_trade_per_10s"),
            "user_bots_enabled": row.get::<bool, _>("user_bots_enabled"),
        }),
    })
}

async fn market_rows(db: &crate::db::Db) -> Result<Vec<Value>> {
    let rows = sqlx::query(
        "SELECT id, tick_size::text AS tick_size, lot_size::text AS lot_size, min_size::text AS min_size, \
                max_slippage_bps, status::text AS status \
         FROM markets WHERE venue_id = $1 ORDER BY id",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "market_id": row.get::<String, _>("id"),
                "tick_size": row.get::<String, _>("tick_size"),
                "lot_size": row.get::<String, _>("lot_size"),
                "min_size": row.get::<String, _>("min_size"),
                "max_slippage_bps": row.get::<i32, _>("max_slippage_bps"),
                "status": row.get::<String, _>("status"),
            })
        })
        .collect())
}
