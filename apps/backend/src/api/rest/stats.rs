//! Personal fill statistics. A session reads its own account. No other account is accepted.

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use sqlx::Row;

use crate::auth;
use crate::errors::{ErrorResponse, ExchangeError, Result};

#[derive(Debug, Deserialize)]
pub struct WindowQuery {
    pub window: Option<String>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct MarketStat {
    pub market_id: String,
    pub fills: i64,
    pub buys: i64,
    pub sells: i64,
    pub quote_volume: String,
    pub fees: String,
    pub vat: String,
    pub tax: String,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct AccountStats {
    pub window: String,
    pub fills: i64,
    pub buys: i64,
    pub sells: i64,
    pub quote_volume: String,
    pub fees: String,
    pub vat: String,
    pub tax: String,
    pub open_orders: i64,
    pub markets: Vec<MarketStat>,
}

pub(crate) fn since(window: Option<&str>) -> Result<(String, Option<DateTime<Utc>>)> {
    let label = window.unwrap_or("30d");
    let start = match label {
        "24h" => Some(Utc::now() - Duration::hours(24)),
        "7d" => Some(Utc::now() - Duration::days(7)),
        "30d" => Some(Utc::now() - Duration::days(30)),
        "all" => None,
        _ => {
            return Err(ExchangeError::InvalidParameter {
                message: "window".into(),
            })
        }
    };
    Ok((label.to_string(), start))
}

fn market_stat(row: &sqlx::postgres::PgRow) -> MarketStat {
    MarketStat {
        market_id: row.get("market_id"),
        fills: row.get("fills"),
        buys: row.get("buys"),
        sells: row.get("sells"),
        quote_volume: row.get("quote_volume"),
        fees: row.get("fees"),
        vat: row.get("vat"),
        tax: row.get("tax"),
    }
}

const ACCOUNT_WHERE: &str = "\
FROM trades t \
JOIN markets m ON m.id = t.market_id \
WHERE m.venue_id = $2 \
  AND (t.buyer_account_id = $1 OR t.seller_account_id = $1) \
  AND ($3::timestamptz IS NULL OR t.timestamp >= $3)";

const ACCOUNT_FIGURES: &str = "\
COUNT(*)::bigint AS fills, \
COUNT(*) FILTER (WHERE t.buyer_account_id = $1)::bigint AS buys, \
COUNT(*) FILTER (WHERE t.seller_account_id = $1)::bigint AS sells, \
COALESCE(SUM(t.quote_amount), 0)::text AS quote_volume, \
COALESCE(SUM( \
    CASE WHEN t.buyer_account_id = $1 THEN t.buyer_fee ELSE 0 END \
    + CASE WHEN t.seller_account_id = $1 THEN t.seller_fee ELSE 0 END \
), 0)::text AS fees, \
COALESCE(SUM( \
    CASE WHEN t.buyer_account_id = $1 THEN t.buyer_vat ELSE 0 END \
    + CASE WHEN t.seller_account_id = $1 THEN t.seller_vat ELSE 0 END \
), 0)::text AS vat, \
COALESCE(SUM(CASE WHEN t.seller_account_id = $1 THEN t.tax_amount ELSE 0 END), 0)::text AS tax";

#[utoipa::path(
    get,
    path = "/api/stats",
    params(("window" = Option<String>, Query, description = "24h, 7d, 30d, or all. Defaults to 30d")),
    responses(
        (status = 200, description = "Fills on this account", body = AccountStats),
        (status = 400, description = "Unknown window", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse)
    ),
    tag = "user"
)]
pub async fn account_stats(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Query(query): Query<WindowQuery>,
) -> Result<Json<AccountStats>> {
    if auth::api_key_attempt(&headers) {
        return Err(ExchangeError::ApiKeyScope);
    }
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let (window, start) = since(query.window.as_deref())?;
    let totals = sqlx::query(&format!("SELECT {ACCOUNT_FIGURES} {ACCOUNT_WHERE}"))
        .bind(account.id)
        .bind(crate::venue::id())
        .bind(start)
        .fetch_one(&state.db.postgres)
        .await?;
    let markets = sqlx::query(&format!(
        "SELECT t.market_id, {ACCOUNT_FIGURES} {ACCOUNT_WHERE} GROUP BY t.market_id ORDER BY SUM(t.quote_amount) DESC, t.market_id"
    ))
    .bind(account.id)
    .bind(crate::venue::id())
    .bind(start)
    .fetch_all(&state.db.postgres)
    .await?;
    let open_orders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM orders WHERE account_id = $1 AND status IN ('pending', 'partially_filled')",
    )
    .bind(account.id)
    .fetch_one(&state.db.postgres)
    .await?;
    Ok(Json(AccountStats {
        window,
        fills: totals.get("fills"),
        buys: totals.get("buys"),
        sells: totals.get("sells"),
        quote_volume: totals.get("quote_volume"),
        fees: totals.get("fees"),
        vat: totals.get("vat"),
        tax: totals.get("tax"),
        open_orders,
        markets: markets.iter().map(market_stat).collect(),
    }))
}
