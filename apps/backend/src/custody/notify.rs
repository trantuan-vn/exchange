//! Transfer status changes reach the API process through PostgreSQL `NOTIFY`, because `custodyd`,
//! `fiatd` and `signer` are separate processes. The notification is sent inside the transaction
//! that changed the status, so it is delivered only if that transaction commits.

use serde::{Deserialize, Serialize};
use sqlx::postgres::PgListener;
use sqlx::{Postgres, Transaction};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::api::TransferEvent;
use crate::models::domain::EngineEvent;

pub const CHANNEL: &str = "exchange_transfer";

#[derive(Debug, Serialize, Deserialize)]
struct Payload {
    venue_id: String,
    account_id: Uuid,
    transfer: TransferEvent,
}

pub fn event(
    kind: &str,
    id: Uuid,
    token: &str,
    amount: u128,
    status: &str,
    tx_hash: Option<&str>,
) -> TransferEvent {
    TransferEvent {
        kind: kind.to_string(),
        id,
        token_ticker: token.to_string(),
        amount: amount.to_string(),
        status: status.to_string(),
        tx_hash: tx_hash.map(str::to_string),
    }
}

pub async fn notify(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
    transfer: TransferEvent,
) -> Result<()> {
    let payload = Payload {
        venue_id: crate::venue::id().to_string(),
        account_id,
        transfer,
    };
    let text = serde_json::to_string(&payload)
        .map_err(|error| ExchangeError::Internal(error.to_string()))?;
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CHANNEL)
        .bind(text)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Forward notifications of this venue as `TransferUpdated`, followed by the owner's balance.
pub fn follow(db: Db, event_tx: broadcast::Sender<EngineEvent>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            if let Err(error) = listen(&db, &event_tx).await {
                log::warn!("transfer listener stopped: {error}; retrying");
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    })
}

async fn listen(db: &Db, event_tx: &broadcast::Sender<EngineEvent>) -> Result<()> {
    let mut listener = PgListener::connect_with(&db.postgres).await?;
    listener.listen(CHANNEL).await?;
    loop {
        let notification = listener.recv().await?;
        let Ok(payload) = serde_json::from_str::<Payload>(notification.payload()) else {
            continue;
        };
        if payload.venue_id != crate::venue::id() {
            continue;
        }
        let token = payload.transfer.token_ticker.clone();
        let _ = event_tx.send(EngineEvent::TransferUpdated {
            account_id: payload.account_id,
            transfer: payload.transfer,
        });
        if let Ok(balance) = db.get_balance(payload.account_id, &token).await {
            let _ = event_tx.send(EngineEvent::BalanceUpdated { balance });
        }
    }
}
