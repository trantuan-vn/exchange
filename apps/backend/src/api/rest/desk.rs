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
    if has(session, "legal") || has(session, "compliance") {
        body.insert("fx_rate".into(), fx_row(db).await?);
    }
    if has(session, "legal")
        || has(session, "compliance")
        || has(session, "market")
        || has(session, "reconciliation")
    {
        body.insert("price_marks".into(), price_mark_current(db).await?);
        body.insert("tokens".into(), Value::Array(token_rows(db).await?));
    }
    if has(session, "market") {
        body.insert("risk_caps".into(), risk_row(db).await?);
        body.insert("markets".into(), Value::Array(market_rows(db).await?));
        body.insert("circuit_breakers".into(), circuit_current(db).await?);
        body.insert("market_risk".into(), market_risk_current(db).await?);
    }
    if has(session, "market") || has(session, "reconciliation") {
        body.insert("asset_policies".into(), asset_policy_current(db).await?);
        body.insert("house_limits".into(), house_limit_current(db).await?);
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

async fn fx_row(db: &crate::db::Db) -> Result<Value> {
    let row = sqlx::query(
        "SELECT vnd_per_usd_numerator::TEXT AS numerator, vnd_per_usd_denominator::TEXT AS denominator, \
                effective_at FROM fx_rates \
         WHERE venue_id = $1 AND pair = 'USDVND' AND effective_at <= NOW() \
         ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .fetch_optional(&db.postgres)
    .await?;
    Ok(match row {
        None => Value::Null,
        Some(row) => serde_json::json!({
            "vnd_per_usd_numerator": row.get::<String, _>("numerator"),
            "vnd_per_usd_denominator": row.get::<String, _>("denominator"),
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        }),
    })
}

async fn risk_row(db: &crate::db::Db) -> Result<Value> {
    let row = sqlx::query(
        "SELECT max_order_quote::text AS max_order_quote, max_open_orders, max_orders_per_minute, \
                max_daily_loss_quote::text AS max_daily_loss_quote, price_band_bps, \
                api_read_per_10s, api_trade_per_10s, user_bots_enabled, effective_at \
         FROM venue_risk_caps WHERE venue_id = $1 AND effective_at <= NOW() \
         ORDER BY effective_at DESC LIMIT 1",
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
            "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
        }),
    })
}

async fn market_rows(db: &crate::db::Db) -> Result<Vec<Value>> {
    let rows = sqlx::query(
        "SELECT m.id, COALESCE(p.tick_size, m.tick_size)::text AS tick_size, \
                COALESCE(p.lot_size, m.lot_size)::text AS lot_size, \
                COALESCE(p.min_size, m.min_size)::text AS min_size, \
                m.max_slippage_bps, m.status::text AS status \
         FROM markets m \
         LEFT JOIN LATERAL ( \
             SELECT tick_size, lot_size, min_size FROM market_param_events \
             WHERE market_id = m.id AND effective_at <= NOW() \
             ORDER BY effective_at DESC LIMIT 1 \
         ) p ON TRUE \
         WHERE m.venue_id = $1 ORDER BY m.id",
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

pub async fn parameters_history(db: &crate::db::Db, session: &StaffSession) -> Result<Value> {
    if !allows(session, PARAM_ROLES) {
        return Err(ExchangeError::RoleForbidden);
    }
    let mut body = Map::new();
    if has(session, "legal") || has(session, "reconciliation") {
        body.insert("tax".into(), tax_history(db).await?);
    }
    if has(session, "legal") || has(session, "support") {
        body.insert("complaints".into(), complaint_history(db).await?);
    }
    if has(session, "compliance") {
        body.insert("surveillance".into(), surveillance_history(db).await?);
        body.insert("travel_rule".into(), travel_history(db).await?);
    }
    if has(session, "legal") || has(session, "compliance") {
        body.insert("fx_rate".into(), fx_history(db).await?);
    }
    if has(session, "legal")
        || has(session, "compliance")
        || has(session, "market")
        || has(session, "reconciliation")
    {
        body.insert("price_marks".into(), price_mark_history(db).await?);
    }
    if has(session, "market") {
        body.insert("risk_caps".into(), risk_history(db).await?);
        body.insert("circuit_breakers".into(), circuit_history(db).await?);
        body.insert("market_risk".into(), market_risk_history(db).await?);
    }
    if has(session, "market") || has(session, "reconciliation") {
        body.insert("asset_policies".into(), asset_policy_history(db).await?);
        body.insert("house_limits".into(), house_limit_history(db).await?);
    }
    Ok(Value::Object(body))
}

async fn tax_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT withholding_bps, rounding, effective_at FROM tax_parameters \
         WHERE venue_id = $1 ORDER BY effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "withholding_bps": row.get::<i32, _>("withholding_bps"),
                    "rounding": row.get::<String, _>("rounding"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                })
            })
            .collect(),
    ))
}

async fn complaint_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT deadline_days, effective_at FROM complaint_parameters \
         WHERE venue_id = $1 ORDER BY effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "deadline_days": row.get::<i32, _>("deadline_days"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                })
            })
            .collect(),
    ))
}

async fn surveillance_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT enabled, wash_window_seconds, cancel_window_seconds, cancel_min_count, \
                cancel_ratio_bps, cancel_move_bps, push_window_seconds, push_min_prints, \
                push_max_print_quote::text AS push_max_print_quote, push_band_bps, \
                risky_window_seconds, shared_window_seconds, shared_min_accounts, \
                pass_window_seconds, pass_near_bps, scan_interval_seconds, \
                house_share_bps, house_window_seconds, effective_at \
         FROM surveillance_parameters \
         WHERE venue_id = $1 ORDER BY effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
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
                })
            })
            .collect(),
    ))
}

async fn circuit_current(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (c.market_id) c.market_id, c.band_bps, c.window_seconds, c.effective_at, c.created_by \
         FROM circuit_breakers c JOIN markets m ON m.id = c.market_id \
         WHERE m.venue_id = $1 AND c.effective_at <= NOW() \
         ORDER BY c.market_id, c.effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "market_id": row.get::<String, _>("market_id"),
                    "band_bps": row.get::<i32, _>("band_bps"),
                    "window_seconds": row.get::<i32, _>("window_seconds"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "created_by": row.get::<uuid::Uuid, _>("created_by"),
                })
            })
            .collect(),
    ))
}

async fn market_risk_current(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (r.market_id) r.market_id, r.max_slippage_bps, r.effective_at, r.created_by \
         FROM market_risk r JOIN markets m ON m.id = r.market_id \
         WHERE m.venue_id = $1 AND r.effective_at <= NOW() \
         ORDER BY r.market_id, r.effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "market_id": row.get::<String, _>("market_id"),
                    "max_slippage_bps": row.get::<i32, _>("max_slippage_bps"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "created_by": row.get::<uuid::Uuid, _>("created_by"),
                })
            })
            .collect(),
    ))
}

async fn asset_policy_current(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (token_ticker) token_ticker, confirmations_credit, confirmations_final, \
                dust_atoms::text AS dust, min_withdrawal_atoms::text AS min_withdrawal, \
                effective_at, opening, created_by \
         FROM asset_policies WHERE venue_id = $1 AND effective_at <= NOW() \
         ORDER BY token_ticker, effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "token": row.get::<String, _>("token_ticker"),
                    "confirmations_credit": row.get::<i32, _>("confirmations_credit"),
                    "confirmations_final": row.get::<i32, _>("confirmations_final"),
                    "dust_atoms": row.get::<String, _>("dust"),
                    "min_withdrawal_atoms": row.get::<String, _>("min_withdrawal"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "opening": row.get::<bool, _>("opening"),
                    "created_by": row.get::<uuid::Uuid, _>("created_by"),
                })
            })
            .collect(),
    ))
}

async fn house_limit_current(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (token_ticker) token_ticker, orders_per_second, max_atoms::text AS max_atoms, \
                effective_at, actor_a, actor_b \
         FROM house_limits WHERE venue_id = $1 AND effective_at <= NOW() \
         ORDER BY token_ticker, effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "token": row.get::<String, _>("token_ticker"),
                    "orders_per_second": row.get::<i32, _>("orders_per_second"),
                    "max_atoms": row.get::<String, _>("max_atoms"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "actor_a": row.get::<uuid::Uuid, _>("actor_a"),
                    "actor_b": row.get::<uuid::Uuid, _>("actor_b"),
                })
            })
            .collect(),
    ))
}

async fn travel_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT travel_rule_usd_cents, effective_at FROM compliance_parameters \
         WHERE venue_id = $1 ORDER BY effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "travel_rule_usd_cents": row.get::<i32, _>("travel_rule_usd_cents"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                })
            })
            .collect(),
    ))
}

async fn token_rows(db: &crate::db::Db) -> Result<Vec<Value>> {
    let rows = sqlx::query("SELECT ticker, name, decimals FROM tokens ORDER BY ticker")
        .fetch_all(&db.postgres)
        .await?;
    Ok(rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "ticker": row.get::<String, _>("ticker"),
                "name": row.get::<String, _>("name"),
                "decimals": row.get::<i32, _>("decimals"),
            })
        })
        .collect())
}

async fn price_mark_current(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (token_ticker) token_ticker, \
                vnd_numerator::TEXT AS numerator, vnd_denominator::TEXT AS denominator, effective_at \
         FROM price_marks \
         WHERE venue_id = $1 AND effective_at <= NOW() \
         ORDER BY token_ticker, effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "token": row.get::<String, _>("token_ticker"),
                    "vnd_numerator": row.get::<String, _>("numerator"),
                    "vnd_denominator": row.get::<String, _>("denominator"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                })
            })
            .collect(),
    ))
}

async fn price_mark_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT token_ticker, vnd_numerator::TEXT AS numerator, vnd_denominator::TEXT AS denominator, \
                effective_at, created_by \
         FROM price_marks WHERE venue_id = $1 ORDER BY token_ticker, effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "token": row.get::<String, _>("token_ticker"),
                    "vnd_numerator": row.get::<String, _>("numerator"),
                    "vnd_denominator": row.get::<String, _>("denominator"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "created_by": row.get::<uuid::Uuid, _>("created_by"),
                })
            })
            .collect(),
    ))
}

async fn fx_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT vnd_per_usd_numerator::TEXT AS numerator, vnd_per_usd_denominator::TEXT AS denominator, \
                effective_at FROM fx_rates \
         WHERE venue_id = $1 AND pair = 'USDVND' ORDER BY effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "vnd_per_usd_numerator": row.get::<String, _>("numerator"),
                    "vnd_per_usd_denominator": row.get::<String, _>("denominator"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                })
            })
            .collect(),
    ))
}

async fn risk_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT max_order_quote::text AS max_order_quote, max_open_orders, max_orders_per_minute, \
                max_daily_loss_quote::text AS max_daily_loss_quote, price_band_bps, \
                api_read_per_10s, api_trade_per_10s, user_bots_enabled, effective_at, \
                actor_a, actor_b, reason \
         FROM venue_risk_caps WHERE venue_id = $1 ORDER BY effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "max_order_quote": row.get::<String, _>("max_order_quote"),
                    "max_open_orders": row.get::<i32, _>("max_open_orders"),
                    "max_orders_per_minute": row.get::<i32, _>("max_orders_per_minute"),
                    "max_daily_loss_quote": row.get::<String, _>("max_daily_loss_quote"),
                    "price_band_bps": row.get::<i32, _>("price_band_bps"),
                    "api_read_per_10s": row.get::<i32, _>("api_read_per_10s"),
                    "api_trade_per_10s": row.get::<i32, _>("api_trade_per_10s"),
                    "user_bots_enabled": row.get::<bool, _>("user_bots_enabled"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "actor_a": row.get::<Option<uuid::Uuid>, _>("actor_a"),
                    "actor_b": row.get::<Option<uuid::Uuid>, _>("actor_b"),
                    "reason": row.get::<Option<String>, _>("reason"),
                })
            })
            .collect(),
    ))
}

async fn circuit_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT c.market_id, c.band_bps, c.window_seconds, c.effective_at, c.created_by \
         FROM circuit_breakers c JOIN markets m ON m.id = c.market_id \
         WHERE m.venue_id = $1 ORDER BY c.effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "market_id": row.get::<String, _>("market_id"),
                    "band_bps": row.get::<i32, _>("band_bps"),
                    "window_seconds": row.get::<i32, _>("window_seconds"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "created_by": row.get::<uuid::Uuid, _>("created_by"),
                })
            })
            .collect(),
    ))
}

async fn market_risk_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT r.market_id, r.max_slippage_bps, r.effective_at, r.created_by \
         FROM market_risk r JOIN markets m ON m.id = r.market_id \
         WHERE m.venue_id = $1 ORDER BY r.effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "market_id": row.get::<String, _>("market_id"),
                    "max_slippage_bps": row.get::<i32, _>("max_slippage_bps"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "created_by": row.get::<uuid::Uuid, _>("created_by"),
                })
            })
            .collect(),
    ))
}

async fn asset_policy_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT token_ticker, confirmations_credit, confirmations_final, dust_atoms::text AS dust, \
                min_withdrawal_atoms::text AS min_withdrawal, effective_at, opening, created_by \
         FROM asset_policies WHERE venue_id = $1 ORDER BY token_ticker, effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "token": row.get::<String, _>("token_ticker"),
                    "confirmations_credit": row.get::<i32, _>("confirmations_credit"),
                    "confirmations_final": row.get::<i32, _>("confirmations_final"),
                    "dust_atoms": row.get::<String, _>("dust"),
                    "min_withdrawal_atoms": row.get::<String, _>("min_withdrawal"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "opening": row.get::<bool, _>("opening"),
                    "created_by": row.get::<uuid::Uuid, _>("created_by"),
                })
            })
            .collect(),
    ))
}

async fn house_limit_history(db: &crate::db::Db) -> Result<Value> {
    let rows = sqlx::query(
        "SELECT token_ticker, orders_per_second, max_atoms::text AS max_atoms, effective_at, actor_a, actor_b \
         FROM house_limits WHERE venue_id = $1 ORDER BY token_ticker, effective_at DESC",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    Ok(Value::Array(
        rows.iter()
            .map(|row| {
                serde_json::json!({
                    "token": row.get::<String, _>("token_ticker"),
                    "orders_per_second": row.get::<i32, _>("orders_per_second"),
                    "max_atoms": row.get::<String, _>("max_atoms"),
                    "effective_at": row.get::<DateTime<Utc>, _>("effective_at"),
                    "actor_a": row.get::<uuid::Uuid, _>("actor_a"),
                    "actor_b": row.get::<uuid::Uuid, _>("actor_b"),
                })
            })
            .collect(),
    ))
}
