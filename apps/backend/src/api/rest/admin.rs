use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::models::api::{AdminRequest, AdminResponse};
use crate::AppState;
use axum::{extract::State, Json};
use chrono::Utc;

use crate::auth;
use crate::db::accounts::session_expiry;

/// Test-only administration: tokens, markets, faucet, and unsigned sessions.
#[utoipa::path(
    post,
    path = "/api/admin",
    request_body = AdminRequest,
    responses(
        (status = 200, description = "Admin operation successful", body = AdminResponse),
        (status = 400, description = "Bad request", body = ErrorResponse)
    ),
    tag = "admin"
)]
pub async fn admin_handler(
    State(state): State<AppState>,
    Json(request): Json<AdminRequest>,
) -> Result<Json<AdminResponse>> {
    match request {
        AdminRequest::CreateToken {
            ticker,
            decimals,
            name,
        } => {
            let token = state.db.create_token(ticker, decimals, name).await?;
            Ok(Json(AdminResponse::CreateToken { token }))
        }
        AdminRequest::CreateMarket {
            base_ticker,
            quote_ticker,
            tick_size,
            lot_size,
            min_size,
            maker_fee_bps,
            taker_fee_bps,
            max_slippage_bps,
            investor_scope,
        } => {
            let market = state
                .db
                .create_market(
                    base_ticker,
                    quote_ticker,
                    tick_size.parse()?,
                    lot_size.parse()?,
                    min_size.parse()?,
                    maker_fee_bps,
                    taker_fee_bps,
                    max_slippage_bps,
                    investor_scope,
                )
                .await?;
            Ok(Json(AdminResponse::CreateMarket {
                market: market.into(),
            }))
        }
        AdminRequest::Faucet {
            signing_address,
            token_ticker,
            amount,
        } => {
            let amount_value = amount
                .parse::<u128>()
                .map_err(|_| ExchangeError::InvalidAmount)?;
            let (account, _) = state.db.get_or_create_account(&signing_address).await?;
            let balance = state
                .db
                .credit_opening(account.id, &token_ticker, amount_value)
                .await?;
            let _ = state
                .event_tx
                .send(crate::models::domain::EngineEvent::BalanceUpdated {
                    balance: balance.clone(),
                });
            Ok(Json(AdminResponse::Faucet {
                account_id: account.id,
                token_ticker,
                amount,
                available: balance.available.to_string(),
            }))
        }
        AdminRequest::IssueSession { signing_address } => {
            let (account, _) = state.db.get_or_create_account(&signing_address).await?;
            let token = {
                let mut bytes = [0u8; 32];
                use rand::RngCore;
                rand::thread_rng().fill_bytes(&mut bytes);
                hex::encode(bytes)
            };
            let expires_at = session_expiry(Utc::now());
            state
                .db
                .create_session(
                    account.id,
                    &auth::token_hash(&token),
                    expires_at,
                    None,
                    Some("issue_session"),
                )
                .await?;
            Ok(Json(AdminResponse::IssueSession {
                token,
                account_id: account.id,
                expires_at,
            }))
        }
        AdminRequest::SimObserve {
            source,
            token_ticker,
            tx_hash,
            output_index,
            address,
            memo,
            amount,
            block_height,
            block_hash,
            tip_height,
        } => {
            let amount = amount
                .parse::<u128>()
                .map_err(|_| ExchangeError::InvalidAmount)?;
            let observation = crate::custody::sim::SimObservation {
                source,
                token: token_ticker,
                tx_hash,
                output_index,
                address,
                memo,
                amount,
                block_height,
                block_hash,
                tip_height,
            };
            let observation_id = crate::custody::sim::sim_observe(&state.db, &observation).await?;
            Ok(Json(AdminResponse::SimObserve { observation_id }))
        }
        AdminRequest::SimReorg {
            source,
            token_ticker,
            height,
            block_hash,
        } => {
            let blocks_replaced = crate::custody::sim::sim_reorg(
                &state.db,
                &source,
                &token_ticker,
                height,
                &block_hash,
            )
            .await?;
            Ok(Json(AdminResponse::SimReorg { blocks_replaced }))
        }
        AdminRequest::SimStatement {
            purpose,
            bank_ref,
            amount,
            narrative,
            counterparty_account,
            counterparty_name,
            reported_balance,
            outcome,
        } => {
            let signed = |raw: &str| {
                raw.trim()
                    .parse::<i128>()
                    .map_err(|_| ExchangeError::InvalidAmount)
            };
            let line = crate::fiat::StatementLine {
                bank_ref,
                amount: signed(&amount)?,
                narrative,
                counterparty_account,
                counterparty_name,
                reported_balance: reported_balance.as_deref().map(signed).transpose()?,
                outcome,
            };
            let keys = crate::kyc::keys()?;
            let imported = crate::fiat::sim_statement(&state.db, &keys, &purpose, &line).await?;
            Ok(Json(AdminResponse::SimStatement {
                statement_line_id: imported.statement_line_id,
                status: imported.status,
            }))
        }
    }
}
