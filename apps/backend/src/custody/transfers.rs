//! Moves between custody addresses of one asset (spec C 8.4). No customer ledger line, and
//! `client_custody` does not change: the reconciliation sees the same `chain_balance` once the
//! move is at final depth.

use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};

/// Two different non-system staff approve the move before the hot signer may sign it.
pub async fn create_wallet_transfer(
    db: &Db,
    token: &str,
    from_address: &str,
    to_address: &str,
    amount: u128,
    approver_a: Uuid,
    approver_b: Uuid,
) -> Result<Uuid> {
    if approver_a == approver_b {
        return Err(ExchangeError::SelfApproval);
    }
    if amount == 0 {
        return Err(ExchangeError::InvalidAmount);
    }
    let venue_id = crate::venue::id();
    let address_id = |address: &str| {
        let address = address.to_string();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM custody_addresses WHERE venue_id = $1 AND token_ticker = $2 AND address = $3",
            )
            .bind(venue_id)
            .bind(token)
            .bind(&address)
            .fetch_optional(&db.postgres)
            .await?
            .ok_or(ExchangeError::AddressInvalid)
        }
    };
    let from_id = address_id(from_address).await?;
    let to_id = address_id(to_address).await?;
    sqlx::query_scalar(
        r#"
        INSERT INTO wallet_transfers (venue_id, token_ticker, from_address_id, to_address_id, amount, approver_a, approver_b)
        VALUES ($1, $2, $3, $4, $5::numeric, $6, $7)
        RETURNING id
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .bind(from_id)
    .bind(to_id)
    .bind(amount.to_string())
    .bind(approver_a)
    .bind(approver_b)
    .fetch_one(&db.postgres)
    .await
    .map_err(ExchangeError::from_raised)
}
