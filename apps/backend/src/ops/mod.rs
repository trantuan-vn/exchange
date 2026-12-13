//! Operations portal: staff sessions, dual control, surveillance, and regulatory exports.
//! The matcher does not read these tables except `circuit_check` after a committed trade.

mod export;
mod foreign;
mod pilot;
mod surveillance;
mod sweep;

use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::Row;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::engine::math::quote_amount;
use crate::errors::{ExchangeError, Result};
use crate::models::domain::{EngineRequest, OrderStatus};

pub use export::{
    licensing_pack, procedure_public, procedures_check, read_procedure, regulatory_report,
    repo_root, retention_export, sha256,
};
pub use foreign::{
    arm as foreign_arm, liquidity_permit, local_report,
    record_authorization as foreign_authorization, seal as seal_venue, tax_policy, SealProfile,
};
pub use pilot::{
    asset_go_live, authorization_record, daily_close, drill_record, house_open, pilot_arm,
    pool_sweep, record_trade_pool, settle_pool, status as pilot_status,
};
pub use surveillance::{dispose as dispose_alert, refresh_metrics, run as run_surveillance, scan};
pub use sweep::{post_ready, request as request_sweep};

fn raised(error: sqlx::Error) -> ExchangeError {
    ExchangeError::from_raised(error)
}

pub fn reject_vn_test_tools() -> std::result::Result<(), String> {
    #[cfg(feature = "test-tools")]
    {
        let venue = std::env::var("VENUE_ID").unwrap_or_else(|_| "internal".into());
        if venue.trim().eq_ignore_ascii_case(crate::venue::VN) {
            return Err("VENUE_ID=vn cannot run a binary built with test-tools".into());
        }
    }
    Ok(())
}

pub fn ops_message(signing_address: &str, nonce: &str, issued_at: i64) -> String {
    let address = signing_address.to_ascii_lowercase();
    if crate::venue::is_internal() {
        format!("ops-session\n{address}\n{nonce}\n{issued_at}")
    } else {
        format!(
            "exchange.ops-session.v2\n{}\n{address}\n{nonce}\n{issued_at}",
            crate::venue::id()
        )
    }
}

fn ops_message_v1(signing_address: &str, nonce: &str, issued_at: i64) -> String {
    format!(
        "ops-session\n{}\n{nonce}\n{issued_at}",
        signing_address.to_ascii_lowercase()
    )
}

#[derive(Debug, Clone)]
pub struct StaffSession {
    pub token: String,
    pub staff_id: Uuid,
    pub display_name: String,
    pub venue_id: String,
    pub roles: Vec<String>,
    pub expires_at: DateTime<Utc>,
    pub may_approve: bool,
}

pub async fn open_staff_session(
    db: &Db,
    signing_address: &str,
    nonce: &str,
    issued_at: i64,
    signature: &str,
    ip: Option<&str>,
) -> Result<StaffSession> {
    let now = Utc::now().timestamp_millis();
    if (now - issued_at).abs() > 60_000 {
        return Err(ExchangeError::BadSignature);
    }
    let message = ops_message(signing_address, nonce, issued_at);
    let recovered = match crate::auth::recover_address(&message, signature) {
        Ok(recovered) => recovered,
        Err(_) if !crate::venue::is_internal() => {
            let legacy = ops_message_v1(signing_address, nonce, issued_at);
            if crate::auth::recover_address(&legacy, signature)
                .ok()
                .is_some_and(|found| found.eq_ignore_ascii_case(signing_address.trim()))
            {
                return Err(ExchangeError::SessionVersion);
            }
            return Err(ExchangeError::BadSignature);
        }
        Err(error) => return Err(error),
    };
    if !recovered.eq_ignore_ascii_case(signing_address.trim()) {
        return Err(ExchangeError::BadSignature);
    }
    let address = signing_address.trim().to_ascii_lowercase();
    let row = sqlx::query(
        "SELECT id, display_name, venue_id, disabled_at FROM staff_members
         WHERE venue_id = $1 AND signing_address = $2 AND NOT is_system",
    )
    .bind(crate::venue::id())
    .bind(&address)
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::Unauthenticated)?;
    let disabled: Option<DateTime<Utc>> = row.get("disabled_at");
    if disabled.is_some() {
        return Err(ExchangeError::Unauthenticated);
    }
    let staff_id: Uuid = row.get("id");
    sqlx::query("DELETE FROM staff_auth_nonces WHERE nonce = $1 AND expires_at <= NOW()")
        .bind(nonce)
        .execute(&db.postgres)
        .await?;
    let inserted = sqlx::query(
        "INSERT INTO staff_auth_nonces (nonce, staff_id, expires_at) VALUES ($1, $2, $3)
         ON CONFLICT (nonce) DO NOTHING",
    )
    .bind(nonce)
    .bind(staff_id)
    .bind(Utc::now() + Duration::minutes(10))
    .execute(&db.postgres)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(ExchangeError::BadSignature);
    }
    let token = hex::encode(rand_token());
    let expires_at = Utc::now() + Duration::hours(8);
    let hash = Sha256::digest(token.as_bytes()).to_vec();
    sqlx::query(
        "INSERT INTO staff_sessions (staff_id, venue_id, token_hash, expires_at, ip)
         SELECT $1, venue_id, $2, $3, $4 FROM staff_members WHERE id = $1",
    )
    .bind(staff_id)
    .bind(&hash)
    .bind(expires_at)
    .bind(ip)
    .execute(&db.postgres)
    .await?;
    load_staff(db, staff_id, token, expires_at).await
}

fn rand_token() -> [u8; 32] {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes
}

async fn load_staff(
    db: &Db,
    staff_id: Uuid,
    token: String,
    expires_at: DateTime<Utc>,
) -> Result<StaffSession> {
    let row = sqlx::query("SELECT display_name, venue_id FROM staff_members WHERE id = $1")
        .bind(staff_id)
        .fetch_one(&db.postgres)
        .await?;
    let roles = role_names(db, staff_id).await?;
    let may_approve: bool = sqlx::query_scalar("SELECT staff_may_approve($1)")
        .bind(staff_id)
        .fetch_one(&db.postgres)
        .await?;
    Ok(StaffSession {
        token,
        staff_id,
        display_name: row.get("display_name"),
        venue_id: row.get("venue_id"),
        roles,
        expires_at,
        may_approve,
    })
}

pub async fn role_names(db: &Db, staff_id: Uuid) -> Result<Vec<String>> {
    let rows = sqlx::query(
        "SELECT role::text AS role FROM (
            SELECT DISTINCT ON (role) role, action
            FROM staff_role_events WHERE staff_id = $1
            ORDER BY role, id DESC
        ) latest WHERE action = 'grant' ORDER BY role",
    )
    .bind(staff_id)
    .fetch_all(&db.postgres)
    .await?;
    Ok(rows.into_iter().map(|row| row.get("role")).collect())
}

pub async fn staff_from_bearer(db: &Db, headers: &axum::http::HeaderMap) -> Result<StaffSession> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ExchangeError::Unauthenticated)?;
    let hash = Sha256::digest(token.as_bytes()).to_vec();
    let row = sqlx::query(
        "SELECT s.staff_id, s.expires_at, s.venue_id
         FROM staff_sessions s
         WHERE s.token_hash = $1",
    )
    .bind(&hash)
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::Unauthenticated)?;
    let expires_at: DateTime<Utc> = row.get("expires_at");
    if expires_at <= Utc::now() {
        return Err(ExchangeError::Unauthenticated);
    }
    let venue: String = row.get("venue_id");
    if venue != crate::venue::id() {
        crate::metrics::inc_venue_mismatch();
        return Err(ExchangeError::VenueMismatch);
    }
    load_staff(db, row.get("staff_id"), token.to_string(), expires_at).await
}

pub async fn revoke_staff_session(db: &Db, headers: &axum::http::HeaderMap) -> Result<()> {
    let session = staff_from_bearer(db, headers).await?;
    let hash = Sha256::digest(session.token.as_bytes()).to_vec();
    sqlx::query("DELETE FROM staff_sessions WHERE token_hash = $1")
        .bind(&hash)
        .execute(&db.postgres)
        .await?;
    Ok(())
}

pub fn require_role(session: &StaffSession, role: &str) -> Result<()> {
    if session.roles.iter().any(|have| have == role) {
        Ok(())
    } else if role == "kyc" {
        Err(ExchangeError::KycForbidden)
    } else {
        Err(ExchangeError::RoleForbidden)
    }
}

pub async fn circuit_after_trade(db: &Db, market_id: &str) -> Result<()> {
    sqlx::query("SELECT circuit_check($1)")
        .bind(market_id)
        .execute(&db.postgres)
        .await
        .map_err(raised)?;
    Ok(())
}

#[derive(Debug)]
pub struct CancelResult {
    pub cancelled: i64,
    pub already_terminal: i64,
    pub order_ids: Vec<Uuid>,
}

pub async fn cancel_open_orders(
    db: &Db,
    market_id: &str,
    actor_a: Uuid,
    actor_b: Uuid,
    engine_tx: Option<&mpsc::Sender<EngineRequest>>,
) -> Result<CancelResult> {
    if actor_a == actor_b {
        return Err(ExchangeError::SelfApproval);
    }
    let gate = sqlx::query(
        "SELECT m.venue_id, m.status::text AS status, c.trading_halted,
                (SELECT decimals FROM tokens WHERE ticker = m.base_ticker) AS decimals
         FROM markets m JOIN venue_controls c ON c.venue_id = m.venue_id
         WHERE m.id = $1",
    )
    .bind(market_id)
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::InvalidParameter {
        message: "market not found".into(),
    })?;
    let status: String = gate.get("status");
    let halted: bool = gate.get("trading_halted");
    if status != "halt" && !halted {
        return Err(ExchangeError::MarketNotHalted);
    }
    let venue: String = gate.get("venue_id");
    let decimals: i32 = gate.get("decimals");
    sqlx::query("SELECT assert_staff($1, $2, 'market', NULL)")
        .bind(actor_a)
        .bind(&venue)
        .execute(&db.postgres)
        .await
        .map_err(raised)?;
    sqlx::query("SELECT assert_staff($1, $2, 'market', NULL)")
        .bind(actor_b)
        .bind(&venue)
        .execute(&db.postgres)
        .await
        .map_err(raised)?;
    let batch_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO cancel_batches (id, market_id, actor_a, actor_b) VALUES ($1, $2, $3, $4)",
    )
    .bind(batch_id)
    .bind(market_id)
    .bind(actor_a)
    .bind(actor_b)
    .execute(&db.postgres)
    .await?;
    let orders = sqlx::query(
        "SELECT id, account_id, side::text AS side, price::text AS price, size::text AS size,
                filled_size::text AS filled_size, status::text AS status
         FROM orders
         WHERE market_id = $1 AND status IN ('pending', 'partially_filled')
         ORDER BY created_at, id",
    )
    .bind(market_id)
    .fetch_all(&db.postgres)
    .await?;
    let mut cancelled = 0i64;
    let mut already = 0i64;
    let mut ids = Vec::new();
    for order in orders {
        let order_id: Uuid = order.get("id");
        let command_id = Uuid::new_v5(
            &Uuid::NAMESPACE_OID,
            format!("cancel:{batch_id}:{order_id}").as_bytes(),
        );
        let seen: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ledger_entries WHERE command_id = $1 AND business_code = 'cancel')",
        )
        .bind(command_id)
        .fetch_one(&db.postgres)
        .await?;
        let status: String = order.get("status");
        if seen || status == "cancelled" {
            already += 1;
            continue;
        }
        let account_id: Uuid = order.get("account_id");
        let side: String = order.get("side");
        let price: u128 = order.get::<String, _>("price").parse()?;
        let size: u128 = order.get::<String, _>("size").parse()?;
        let filled: u128 = order.get::<String, _>("filled_size").parse()?;
        let (token, amount) = if side == "buy" {
            let market = db.get_market(market_id).await?;
            let original = quote_amount(price, size, decimals as u8)?;
            let fills =
                sqlx::query("SELECT size::text AS size FROM trades WHERE buyer_order_id = $1")
                    .bind(order_id)
                    .fetch_all(&db.postgres)
                    .await?;
            let mut released = 0u128;
            for fill in fills {
                let fill_size: u128 = fill.get::<String, _>("size").parse()?;
                released = released.saturating_add(quote_amount(price, fill_size, decimals as u8)?);
            }
            (market.quote_ticker, original.saturating_sub(released))
        } else {
            let market = db.get_market(market_id).await?;
            (market.base_ticker, size.saturating_sub(filled))
        };
        let mut tx = db.begin_transaction().await?;
        if amount > 0 {
            let lines = vec![
                LedgerLine::debit(
                    LedgerAccount::ClientLocked,
                    Some(account_id),
                    token.as_str(),
                    amount,
                ),
                LedgerLine::credit(
                    LedgerAccount::ClientAvailable,
                    Some(account_id),
                    token.as_str(),
                    amount,
                ),
            ];
            db.post_ledger(&mut tx, Uuid::new_v4(), command_id, "cancel", &lines)
                .await?;
        }
        Db::update_order_fill_tx(&mut tx, order_id, filled, OrderStatus::Cancelled).await?;
        tx.commit().await.map_err(raised)?;
        cancelled += 1;
        ids.push(order_id);
    }
    if let Some(engine_tx) = engine_tx {
        let _ = engine_tx
            .send(EngineRequest::DropResting {
                market_id: market_id.to_string(),
                order_ids: ids.clone(),
            })
            .await;
    }
    Ok(CancelResult {
        cancelled,
        already_terminal: already,
        order_ids: ids,
    })
}

/// Two different staff of this venue turn customer bots on or off.
/// Writes `audit_log` action `user_bots_enabled`. The same person cannot approve alone.
pub async fn set_user_bots_enabled(
    db: &Db,
    actor_a: Uuid,
    actor_b: Uuid,
    enabled: bool,
    reason: &str,
) -> Result<()> {
    if actor_a == actor_b {
        return Err(ExchangeError::SelfApproval);
    }
    approver(db, actor_a).await?;
    approver(db, actor_b).await?;
    let venue_id = crate::venue::id();
    let mut tx = db.postgres.begin().await?;
    let controls =
        sqlx::query("UPDATE venue_controls SET user_bots_enabled = $1 WHERE venue_id = $2")
            .bind(enabled)
            .bind(venue_id)
            .execute(&mut *tx)
            .await?;
    if controls.rows_affected() != 1 {
        return Err(ExchangeError::InvalidParameter {
            message: "venue controls are missing".to_string(),
        });
    }
    let caps = sqlx::query("UPDATE venue_risk_caps SET user_bots_enabled = $1 WHERE venue_id = $2")
        .bind(enabled)
        .bind(venue_id)
        .execute(&mut *tx)
        .await?;
    if caps.rows_affected() != 1 {
        return Err(ExchangeError::RiskCapMissing);
    }
    sqlx::query(
        "INSERT INTO audit_log (actor_staff_id, action, detail) VALUES ($1, 'user_bots_enabled', $2)",
    )
    .bind(actor_a)
    .bind(serde_json::json!({
        "enabled": enabled,
        "reason": reason,
        "actor_b": actor_b,
    }))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn approver(db: &Db, staff_id: Uuid) -> Result<()> {
    let row = sqlx::query(
        "SELECT venue_id, is_system, disabled_at IS NOT NULL AS disabled, staff_may_approve(id) AS may
         FROM staff_members WHERE id = $1",
    )
    .bind(staff_id)
    .fetch_optional(&db.postgres)
    .await?;
    let Some(row) = row else {
        return Err(ExchangeError::RoleForbidden);
    };
    let venue_id: String = row.get("venue_id");
    let system: bool = row.get("is_system");
    let disabled: bool = row.get("disabled");
    let may: bool = row.get("may");
    if venue_id != crate::venue::id() || system || disabled || !may {
        return Err(ExchangeError::RoleForbidden);
    }
    Ok(())
}
