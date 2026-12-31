//! Send approved VND withdrawals to the same rail staff selected for statements.
//! Settlement still waits for the outgoing statement line.

use sqlx::Row;
use uuid::Uuid;

use super::feed::{load_config, submit_http_payout, write_payout_file};
use crate::db::Db;
use crate::errors::Result;
use crate::kyc::PiiKeys;

pub async fn submit_ready(db: &Db, keys: &PiiKeys) -> Result<usize> {
    let Some(config) = load_config(db, keys).await? else {
        return Ok(0);
    };
    let rows = sqlx::query(
        r#"
        SELECT w.id, w.amount::TEXT AS amount, w.destination, p.reference_code, p.purpose
        FROM withdrawal_requests w
        JOIN payment_instructions p ON p.withdrawal_id = w.id
        WHERE w.venue_id = $1 AND w.token_ticker = 'VND' AND w.status = 'approved'
          AND NOT EXISTS (SELECT 1 FROM fiat_payouts f WHERE f.withdrawal_id = w.id)
        ORDER BY w.created_at
        "#,
    )
    .bind(crate::venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let mut sent = 0;
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let amount: String = row.try_get("amount")?;
        let destination: String = row.try_get("destination")?;
        let reference: String = row.try_get("reference_code")?;
        let purpose: String = row.try_get("purpose")?;
        let body = serde_json::json!({
            "reference": reference,
            "amount": amount,
            "destination_account": destination,
            "purpose": purpose,
            "source_purpose": "client",
            "participant_id": config.participant_id,
        });
        let rail_ref = match config.kind.as_str() {
            "bank_api" => submit_http_payout(&config, "/v1/payouts", &body).await?,
            "napas" => submit_http_payout(&config, "/napas/v2/payment", &body).await?,
            "file" => {
                let name = format!("{reference}.json");
                write_payout_file(&config, &name, &body).await?;
                name
            }
            _ => continue,
        };
        sqlx::query(
            "INSERT INTO fiat_payouts (withdrawal_id, venue_id, rail_ref) VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(crate::venue::id())
        .bind(&rail_ref)
        .execute(&db.postgres)
        .await?;
        sent += 1;
        log::info!("submitted VND payout {reference}");
    }
    Ok(sent)
}
