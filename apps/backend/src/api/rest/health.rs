use std::sync::atomic::Ordering;

use crate::models::ApiResponse;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = 200, description = "Health check response", body = ApiResponse)
    )
)]
pub async fn health_check(State(state): State<crate::AppState>) -> Response {
    if state.draining.load(Ordering::SeqCst)
        || (state.shed_ws_readiness && crate::metrics::ws_hard_reached())
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    Json(ApiResponse {
        message: "Backend is running!".to_string(),
        timestamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    })
    .into_response()
}
