//! Live signing book. The coordinator reads the staff rows itself and does not
//! trust a ceiling or destination copied into the signing request.

use sqlx::{PgPool, Row};

use super::cluster::{AssetCeiling, Hold};
use crate::custody::adapter::Declaration;
use crate::custody::signer::{SignKind, SigningRequest};

pub struct LiveBook {
    pool: PgPool,
}

impl LiveBook {
    pub async fn connect(url: &str) -> anyhow::Result<Self> {
        let pool = crate::db::pg::connect_mpc(url, 5).await?;
        Ok(Self { pool })
    }

    pub async fn ceiling(&self, venue_id: &str, token: &str) -> Result<AssetCeiling, Hold> {
        let row = sqlx::query(
            "SELECT token_ticker, hot_per_tx::TEXT AS hot_per_tx, hot_daily::TEXT AS hot_daily,
                    warm_per_tx::TEXT AS warm_per_tx, warm_daily::TEXT AS warm_daily,
                    gas_atoms::TEXT AS gas_atoms, network::TEXT AS network, network_id, contract
             FROM asset_policies
             WHERE venue_id = $1 AND token_ticker = $2 AND effective_at <= CURRENT_TIMESTAMP
             ORDER BY effective_at DESC LIMIT 1",
        )
        .bind(venue_id)
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| Hold::Book)?
        .ok_or(Hold::Limit)?;

        let enabled: Option<bool> = sqlx::query_scalar(
            "SELECT withdrawals_enabled FROM asset_controls
             WHERE venue_id = $1 AND token_ticker = $2",
        )
        .bind(venue_id)
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| Hold::Book)?;
        if enabled == Some(false) {
            return Err(Hold::Paused);
        }

        let chain = Declaration::parse(
            row.try_get::<String, _>("network")
                .map_err(|_| Hold::Book)?
                .as_str(),
            row.try_get::<String, _>("network_id")
                .map_err(|_| Hold::Book)?
                .as_str(),
            row.try_get::<Option<String>, _>("contract")
                .map_err(|_| Hold::Book)?
                .as_deref(),
        )
        .map_err(|_| Hold::Body)?;

        Ok(AssetCeiling {
            token: row.try_get("token_ticker").map_err(|_| Hold::Book)?,
            hot_per_tx: atoms(&row, "hot_per_tx")?,
            hot_daily: atoms(&row, "hot_daily")?,
            warm_per_tx: atoms(&row, "warm_per_tx")?,
            warm_daily: atoms(&row, "warm_daily")?,
            max_gas: atoms(&row, "gas_atoms")?,
            chain,
        })
    }

    pub async fn destination_ok(&self, request: &SigningRequest) -> Result<(), Hold> {
        let ignores_case = self
            .ceiling(&request.venue_id, &request.token)
            .await
            .ok()
            .is_some_and(|ceiling| ceiling.chain.ignores_case(&request.destination));
        match request.kind {
            SignKind::Withdrawal => {
                let outcome: Option<String> = sqlx::query_scalar(
                    "SELECT outcome::TEXT FROM address_screenings
                     WHERE venue_id = $1 AND token_ticker = $2
                       AND (address = $3 OR ($4 AND lower(address) = lower($3)))
                     ORDER BY at DESC, id LIMIT 1",
                )
                .bind(&request.venue_id)
                .bind(&request.token)
                .bind(&request.destination)
                .bind(ignores_case)
                .fetch_optional(&self.pool)
                .await
                .map_err(|_| Hold::Book)?;
                if outcome.as_deref() == Some("clear") {
                    Ok(())
                } else {
                    Err(Hold::Whitelist)
                }
            }
            SignKind::WalletTransfer => {
                let found: Option<i32> = sqlx::query_scalar(
                    "SELECT 1 FROM custody_addresses
                     WHERE venue_id = $1 AND token_ticker = $2 AND active
                       AND account_id IS NULL
                       AND (address = $3 OR ($4 AND lower(address) = lower($3)))
                     LIMIT 1",
                )
                .bind(&request.venue_id)
                .bind(&request.token)
                .bind(&request.destination)
                .bind(ignores_case)
                .fetch_optional(&self.pool)
                .await
                .map_err(|_| Hold::Book)?;
                if found.is_some() {
                    Ok(())
                } else {
                    Err(Hold::Whitelist)
                }
            }
        }
    }
}

fn atoms(row: &sqlx::postgres::PgRow, column: &str) -> Result<u128, Hold> {
    let text: String = row.try_get(column).map_err(|_| Hold::Book)?;
    text.parse().map_err(|_| Hold::Book)
}
