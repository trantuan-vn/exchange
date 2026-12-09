use axum::extract::{Query, State};
use axum::Json;
use chrono::Utc;

use crate::db::fees::FeeSchedule;
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::{ApiFeeSchedule, FeesQuery, FeesResponse};
use crate::venue;

#[utoipa::path(
    get,
    path = "/api/fees",
    params(
        ("market_id" = Option<String>, Query, description = "Market id. Omit for venue-wide schedules only")
    ),
    responses(
        (status = 200, description = "Schedule in force and announced schedules", body = FeesResponse),
        (status = 404, description = "Market not found", body = ErrorResponse)
    ),
    tag = "fees"
)]
pub async fn fees(
    State(state): State<crate::AppState>,
    Query(query): Query<FeesQuery>,
) -> Result<Json<FeesResponse>> {
    let now = Utc::now();
    let venue_id = venue::id();
    let current = match query.market_id.as_deref() {
        Some(market_id) => {
            let market = state.db.get_market(market_id).await?;
            match state
                .db
                .effective_fee_schedule(venue_id, &market.id, now)
                .await
            {
                Ok(Some(schedule)) => Some(api_schedule(&schedule)),
                Ok(None) => Some(ApiFeeSchedule {
                    id: None,
                    market_id: Some(market.id.clone()),
                    maker_fee_bps: market.maker_fee_bps.to_string(),
                    taker_fee_bps: market.taker_fee_bps.to_string(),
                    vat_bps: "0".to_string(),
                    announced_at: None,
                    effective_at: None,
                }),
                Err(ExchangeError::FeeScheduleMissing) => None,
                Err(error) => return Err(error),
            }
        }
        None => state
            .db
            .effective_venue_fee_schedule(venue_id, now)
            .await?
            .as_ref()
            .map(api_schedule),
    };
    let upcoming = state
        .db
        .list_upcoming_fee_schedules(venue_id, query.market_id.as_deref(), now)
        .await?
        .iter()
        .map(api_schedule)
        .collect();
    Ok(Json(FeesResponse { current, upcoming }))
}

fn api_schedule(schedule: &FeeSchedule) -> ApiFeeSchedule {
    ApiFeeSchedule {
        id: Some(schedule.id.to_string()),
        market_id: schedule.market_id.clone(),
        maker_fee_bps: schedule.maker_fee_bps.to_string(),
        taker_fee_bps: schedule.taker_fee_bps.to_string(),
        vat_bps: schedule.vat_bps.to_string(),
        announced_at: Some(schedule.announced_at),
        effective_at: Some(schedule.effective_at),
    }
}
