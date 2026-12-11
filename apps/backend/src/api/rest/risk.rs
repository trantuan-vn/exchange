//! Customer risk limits. A session may tighten a venue cap. It cannot loosen one.
//! API keys cannot write these rows.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;

use crate::auth;
use crate::db::risk::{effective_caps, parse_u128, AccountRiskLimits, RiskCaps};
use crate::errors::{ErrorResponse, ExchangeError, Result};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct RiskLimitValues {
    #[serde(default)]
    pub max_order_quote: Option<String>,
    #[serde(default)]
    pub max_open_orders: Option<i32>,
    #[serde(default)]
    pub max_orders_per_minute: Option<i32>,
    #[serde(default)]
    pub max_daily_loss_quote: Option<String>,
    #[serde(default)]
    pub price_band_bps: Option<i32>,
    #[serde(default)]
    pub api_read_per_10s: Option<i32>,
    #[serde(default)]
    pub api_trade_per_10s: Option<i32>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RiskLimitsResponse {
    pub venue: RiskLimitValues,
    pub account: RiskLimitValues,
    pub effective: RiskLimitValues,
}

fn session_only(headers: &HeaderMap) -> Result<()> {
    if auth::api_key_attempt(headers) {
        return Err(ExchangeError::ApiKeyScope);
    }
    Ok(())
}

fn view_caps(caps: &RiskCaps) -> RiskLimitValues {
    RiskLimitValues {
        max_order_quote: Some(caps.max_order_quote.to_string()),
        max_open_orders: Some(caps.max_open_orders),
        max_orders_per_minute: Some(caps.max_orders_per_minute),
        max_daily_loss_quote: Some(caps.max_daily_loss_quote.to_string()),
        price_band_bps: Some(caps.price_band_bps),
        api_read_per_10s: Some(caps.api_read_per_10s),
        api_trade_per_10s: Some(caps.api_trade_per_10s),
    }
}

fn view_account(limits: &AccountRiskLimits) -> RiskLimitValues {
    RiskLimitValues {
        max_order_quote: limits.max_order_quote.map(|value| value.to_string()),
        max_open_orders: limits.max_open_orders,
        max_orders_per_minute: limits.max_orders_per_minute,
        max_daily_loss_quote: limits.max_daily_loss_quote.map(|value| value.to_string()),
        price_band_bps: limits.price_band_bps,
        api_read_per_10s: limits.api_read_per_10s,
        api_trade_per_10s: limits.api_trade_per_10s,
    }
}

fn response(venue: &RiskCaps, account: &AccountRiskLimits) -> RiskLimitsResponse {
    let effective = effective_caps(venue, account);
    RiskLimitsResponse {
        venue: view_caps(venue),
        account: view_account(account),
        effective: view_caps(&effective),
    }
}

fn parse_limits(input: &RiskLimitValues) -> Result<AccountRiskLimits> {
    Ok(AccountRiskLimits {
        max_order_quote: optional_quote(input.max_order_quote.as_deref())?,
        max_open_orders: optional_count(input.max_open_orders)?,
        max_orders_per_minute: optional_count(input.max_orders_per_minute)?,
        max_daily_loss_quote: optional_quote(input.max_daily_loss_quote.as_deref())?,
        price_band_bps: optional_count(input.price_band_bps)?,
        api_read_per_10s: optional_count(input.api_read_per_10s)?,
        api_trade_per_10s: optional_count(input.api_trade_per_10s)?,
    })
}

fn optional_quote(value: Option<&str>) -> Result<Option<u128>> {
    match value {
        None => Ok(None),
        Some(value) => Ok(Some(parse_u128(value.to_string())?)),
    }
}

fn optional_count(value: Option<i32>) -> Result<Option<i32>> {
    match value {
        Some(value) if value < 0 => Err(ExchangeError::InvalidParameter {
            message: "risk limit must be an integer".to_string(),
        }),
        other => Ok(other),
    }
}

/// A value above the venue cap is refused and nothing is written.
fn within_venue(venue: &RiskCaps, limits: &AccountRiskLimits) -> Result<()> {
    let over = limits
        .max_order_quote
        .is_some_and(|value| value > venue.max_order_quote)
        || limits
            .max_open_orders
            .is_some_and(|value| value > venue.max_open_orders)
        || limits
            .max_orders_per_minute
            .is_some_and(|value| value > venue.max_orders_per_minute)
        || limits
            .max_daily_loss_quote
            .is_some_and(|value| value > venue.max_daily_loss_quote)
        || limits
            .price_band_bps
            .is_some_and(|value| value > venue.price_band_bps)
        || limits
            .api_read_per_10s
            .is_some_and(|value| value > venue.api_read_per_10s)
        || limits
            .api_trade_per_10s
            .is_some_and(|value| value > venue.api_trade_per_10s);
    if over {
        return Err(ExchangeError::RiskLimit);
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/api/risk-limits",
    responses(
        (status = 200, description = "Venue caps and the effective customer caps", body = RiskLimitsResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot read limits", body = ErrorResponse),
        (status = 503, description = "Venue caps are missing", body = ErrorResponse)
    ),
    tag = "risk"
)]
pub async fn get_limits(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<RiskLimitsResponse>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let (venue, account_limits) = state.db.risk_caps_for(account.id).await?;
    Ok(Json(response(&venue, &account_limits)))
}

#[utoipa::path(
    put,
    path = "/api/risk-limits",
    request_body = RiskLimitValues,
    responses(
        (status = 200, description = "Customer caps stored", body = RiskLimitsResponse),
        (status = 400, description = "Above the venue cap or not an integer", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "API key cannot write limits", body = ErrorResponse),
        (status = 503, description = "Venue caps are missing", body = ErrorResponse)
    ),
    tag = "risk"
)]
pub async fn put_limits(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(input): Json<RiskLimitValues>,
) -> Result<Json<RiskLimitsResponse>> {
    session_only(&headers)?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    let (venue, _) = state.db.risk_caps_for(account.id).await?;
    let limits = parse_limits(&input)?;
    within_venue(&venue, &limits)?;
    state
        .db
        .upsert_account_risk_limits(account.id, &limits)
        .await?;
    Ok(Json(response(&venue, &limits)))
}
