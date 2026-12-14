//! Edge forwards a customer command without minting a new `command_id`.
//! Two seconds without a stored outcome is `OUTCOME_UNKNOWN`, not a failure.

use std::time::Duration;

use axum::response::Response;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::db::events::StoredOutcome;
use crate::db::Db;
use crate::errors::ExchangeError;
use crate::metrics;
use crate::models::api::{OrderCancelled, OrderPlaced, OrdersCancelled, TradeResponse};
use crate::models::domain::{
    CancelAllCommand, CancelCommand, EngineRequest, OrderSource, PlaceCommand,
};

pub const OUTCOME_WAIT: Duration = Duration::from_secs(2);

pub fn expected_san(venue_id: &str) -> String {
    format!("spiffe://{venue_id}/sa/edge-api")
}

pub fn allows_identity(venue_id: &str, san: Option<&str>) -> bool {
    san == Some(expected_san(venue_id).as_str())
}

/// Full jitter. Attempt 0 is uniform on `[0, 5000)` ms. Later attempts double
/// that ceiling, capped at 30 seconds. `unit` is in `[0, 1)`.
pub fn jitter_delay_ms(attempt: u32, unit: f64) -> u64 {
    let unit = unit.clamp(0.0, 0.999_999);
    let ceiling = if attempt == 0 {
        5_000_u64
    } else {
        5_000_u64
            .saturating_mul(1_u64 << attempt.min(16))
            .min(30_000)
    };
    (unit * ceiling as f64) as u64
}

pub fn prepare_forward(mut body: Value, account_id: Uuid) -> Value {
    let command_id = body.get("command_id").cloned();
    if let Some(object) = body.as_object_mut() {
        object.insert("account_id".to_string(), json!(account_id));
        if let Some(command_id) = command_id {
            object.insert("command_id".to_string(), command_id);
        }
    }
    body
}

pub fn command_id_of(body: &Value) -> Option<Uuid> {
    body.get("command_id")
        .and_then(|value| value.as_str())
        .and_then(|value| Uuid::parse_str(value).ok())
}

pub async fn wait_stored(
    db: &Db,
    command_id: Uuid,
    timeout: Duration,
) -> Result<StoredOutcome, ExchangeError> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if let Some(outcome) = stored(db, command_id).await? {
            return Ok(outcome);
        }
        if tokio::time::Instant::now() >= deadline {
            metrics::inc_outcome_unknown();
            return Err(ExchangeError::OutcomeUnknown);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn stored(db: &Db, command_id: Uuid) -> Result<Option<StoredOutcome>, ExchangeError> {
    let row = sqlx::query(
        "SELECT result FROM engine_events
         WHERE command_id = $1 AND state IN ('committed', 'rejected')
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(command_id)
    .fetch_optional(&db.postgres)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    use sqlx::Row;
    let result: Value = row.get("result");
    let http_status = result
        .get("http_status")
        .and_then(|value| value.as_u64())
        .unwrap_or(500) as u16;
    let body = result.get("body").cloned().unwrap_or(Value::Null);
    let state = if http_status == 200 {
        "committed"
    } else {
        "rejected"
    };
    Ok(Some(StoredOutcome {
        state: state.to_string(),
        http_status,
        body,
    }))
}

/// Customer-facing forward. A stored outcome wins over a timeout, a transport
/// error, or an HTTP 500. `ACCOUNT_QUEUE`, `SHED`, and `QUEUE_FULL` pass through.
pub async fn forward_to_customer(
    db: &Db,
    url: &str,
    body: &Value,
) -> Result<Response, ExchangeError> {
    let (status, value) = call_door(db, url, body).await?;
    Response::builder()
        .status(status)
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .body(axum::body::Body::from(value.to_string()))
        .map_err(|error| ExchangeError::Internal(error.to_string()))
}

pub async fn call_door(db: &Db, url: &str, body: &Value) -> Result<(u16, Value), ExchangeError> {
    match crate::command_port::post_json(url, body).await {
        Ok((status, value)) if status < 500 || definite_gate(status, &value) => Ok((status, value)),
        _ => {
            if let Some(id) = command_id_of(body) {
                if let Some(stored) = stored(db, id).await? {
                    return Ok((stored.http_status, stored.body));
                }
            }
            metrics::inc_outcome_unknown();
            Err(ExchangeError::OutcomeUnknown)
        }
    }
}

fn definite_gate(status: u16, value: &Value) -> bool {
    if status != 429 && status != 503 {
        return false;
    }
    matches!(
        value.get("code").and_then(|item| item.as_str()),
        Some("ACCOUNT_QUEUE" | "QUEUE_FULL" | "SHED")
    )
}

pub async fn drive(db: Db, url: String, mut rx: mpsc::Receiver<EngineRequest>) {
    while let Some(request) = rx.recv().await {
        match request {
            EngineRequest::Place(command) => {
                let PlaceCommand {
                    command_id,
                    account_id,
                    market_id,
                    side,
                    order_type,
                    price,
                    size,
                    ip,
                    device_id,
                    source,
                    response_tx,
                    ..
                } = command;
                let body = json!({
                    "type": "place_order",
                    "command_id": command_id,
                    "account_id": account_id,
                    "market_id": market_id,
                    "side": side,
                    "order_type": order_type,
                    "price": price.to_string(),
                    "size": size.to_string(),
                    "source": source.unwrap_or(OrderSource::Api).as_str(),
                    "client_ip": ip,
                    "device_id": device_id,
                });
                let result = place_result(&db, &url, &body).await;
                if let Some(tx) = response_tx {
                    let _ = tx.send(result);
                }
            }
            EngineRequest::Cancel(command) => {
                let CancelCommand {
                    command_id,
                    account_id,
                    order_id,
                    ip,
                    device_id,
                    response_tx,
                    ..
                } = command;
                let body = json!({
                    "type": "cancel_order",
                    "command_id": command_id,
                    "account_id": account_id,
                    "order_id": order_id,
                    "client_ip": ip,
                    "device_id": device_id,
                });
                let result = cancel_result(&db, &url, &body).await;
                if let Some(tx) = response_tx {
                    let _ = tx.send(result);
                }
            }
            EngineRequest::CancelAll(command) => {
                let CancelAllCommand {
                    command_id,
                    account_id,
                    market_id,
                    ip,
                    device_id,
                    response_tx,
                    ..
                } = command;
                let body = json!({
                    "type": "cancel_all_orders",
                    "command_id": command_id,
                    "account_id": account_id,
                    "market_id": market_id,
                    "client_ip": ip,
                    "device_id": device_id,
                });
                let result = cancel_all_result(&db, &url, &body).await;
                if let Some(tx) = response_tx {
                    let _ = tx.send(result);
                }
            }
            EngineRequest::DropResting {
                market_id,
                order_ids,
            } => {
                let body = json!({
                    "type": "drop_resting",
                    "market_id": market_id,
                    "order_ids": order_ids,
                });
                let _ = call_door(&db, &url, &body).await;
            }
        }
    }
}

async fn place_result(db: &Db, url: &str, body: &Value) -> Result<OrderPlaced, ExchangeError> {
    let (status, value) = call_door(db, url, body).await?;
    if status != 200 {
        return Err(error_from_body(&value));
    }
    match serde_json::from_value::<TradeResponse>(value)
        .map_err(|_| ExchangeError::EngineReceiveFailed)?
    {
        TradeResponse::PlaceOrder { order, trades } => Ok(OrderPlaced { order, trades }),
        _ => Err(ExchangeError::EngineReceiveFailed),
    }
}

async fn cancel_result(db: &Db, url: &str, body: &Value) -> Result<OrderCancelled, ExchangeError> {
    let (status, value) = call_door(db, url, body).await?;
    if status != 200 {
        return Err(error_from_body(&value));
    }
    match serde_json::from_value::<TradeResponse>(value)
        .map_err(|_| ExchangeError::EngineReceiveFailed)?
    {
        TradeResponse::CancelOrder { order_id } => Ok(OrderCancelled { order_id }),
        _ => Err(ExchangeError::EngineReceiveFailed),
    }
}

async fn cancel_all_result(
    db: &Db,
    url: &str,
    body: &Value,
) -> Result<OrdersCancelled, ExchangeError> {
    let (status, value) = call_door(db, url, body).await?;
    if status != 200 {
        return Err(error_from_body(&value));
    }
    match serde_json::from_value::<TradeResponse>(value)
        .map_err(|_| ExchangeError::EngineReceiveFailed)?
    {
        TradeResponse::CancelAllOrders {
            cancelled_order_ids,
            count,
        } => Ok(OrdersCancelled {
            cancelled_order_ids,
            count,
        }),
        _ => Err(ExchangeError::EngineReceiveFailed),
    }
}

fn error_from_body(value: &Value) -> ExchangeError {
    let code = value
        .get("code")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    match code {
        "ACCOUNT_QUEUE" => ExchangeError::AccountQueue,
        "QUEUE_FULL" => ExchangeError::QueueFull,
        "SHED" => ExchangeError::Shed,
        "OUTCOME_UNKNOWN" => ExchangeError::OutcomeUnknown,
        "FORBIDDEN" => ExchangeError::Forbidden,
        "INVALID_PRICE" => ExchangeError::InvalidPrice,
        "INVALID_SIZE" => ExchangeError::InvalidSize,
        _ => ExchangeError::Internal(code.to_string()),
    }
}
