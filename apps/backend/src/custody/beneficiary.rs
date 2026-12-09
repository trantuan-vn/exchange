//! Beneficiary threshold (spec C 11). No default rate: a missing rate or price mark makes the
//! beneficiary required.

use sqlx::{Executor, Postgres, Row};

use super::atoms;
use crate::errors::{ExchangeError, Result};
use crate::models::api::ApiBeneficiary;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Valuation {
    pub value_vnd: Option<u128>,
    pub threshold_vnd: Option<u128>,
    pub required: bool,
    /// The rate or the price mark is missing.
    pub missing_price: bool,
}

fn ceil_div(numerator: u128, denominator: u128) -> Result<u128> {
    if denominator == 0 {
        return Err(ExchangeError::Internal("zero denominator".to_string()));
    }
    Ok(numerator.div_ceil(denominator))
}

fn overflow() -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: "amount too large to value".to_string(),
    }
}

/// `threshold_vnd = ceil(cents * num / (100 * den))`.
pub fn threshold_vnd(
    travel_rule_usd_cents: u128,
    numerator: u128,
    denominator: u128,
) -> Result<u128> {
    let top = travel_rule_usd_cents
        .checked_mul(numerator)
        .ok_or_else(overflow)?;
    let bottom = denominator.checked_mul(100).ok_or_else(overflow)?;
    ceil_div(top, bottom)
}

/// `value_vnd = ceil(amount * mark_num / mark_den)`.
pub fn value_vnd(amount: u128, numerator: u128, denominator: u128) -> Result<u128> {
    ceil_div(
        amount.checked_mul(numerator).ok_or_else(overflow)?,
        denominator,
    )
}

pub async fn valuation<'e, E>(
    executor: E,
    venue_id: &str,
    token: &str,
    amount: u128,
) -> Result<Valuation>
where
    E: Executor<'e, Database = Postgres> + Copy,
{
    let cents: Option<i32> = sqlx::query_scalar(
        "SELECT travel_rule_usd_cents FROM compliance_parameters
         WHERE venue_id = $1 AND effective_at <= CURRENT_TIMESTAMP ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue_id)
    .fetch_optional(executor)
    .await?;
    let rate = sqlx::query(
        "SELECT vnd_per_usd_numerator::TEXT AS num, vnd_per_usd_denominator::TEXT AS den FROM fx_rates
         WHERE venue_id = $1 AND pair = 'USDVND' AND effective_at <= CURRENT_TIMESTAMP
         ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue_id)
    .fetch_optional(executor)
    .await?;
    let threshold = match (cents, rate) {
        (Some(cents), Some(rate)) => Some(threshold_vnd(
            u128::try_from(cents.max(0)).unwrap_or(0),
            atoms(&rate, "num")?,
            atoms(&rate, "den")?,
        )?),
        _ => None,
    };
    let value = if token == "VND" {
        Some(amount)
    } else {
        let mark = sqlx::query(
            "SELECT vnd_numerator::TEXT AS num, vnd_denominator::TEXT AS den FROM price_marks
             WHERE venue_id = $1 AND token_ticker = $2 AND effective_at <= CURRENT_TIMESTAMP
             ORDER BY effective_at DESC LIMIT 1",
        )
        .bind(venue_id)
        .bind(token)
        .fetch_optional(executor)
        .await?;
        match mark {
            Some(mark) => Some(value_vnd(
                amount,
                atoms(&mark, "num")?,
                atoms(&mark, "den")?,
            )?),
            None => None,
        }
    };
    let missing_price = threshold.is_none() || value.is_none();
    let required = match (value, threshold) {
        (Some(value), Some(threshold)) => value >= threshold,
        _ => true,
    };
    Ok(Valuation {
        value_vnd: value,
        threshold_vnd: threshold,
        required,
        missing_price,
    })
}

fn present(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Full name, address, and the destination repeated. `account_number` compares digits only.
pub fn complete(beneficiary: Option<&ApiBeneficiary>, destination: &str, fiat: bool) -> bool {
    let Some(beneficiary) = beneficiary else {
        return false;
    };
    if present(&beneficiary.full_name).is_none() || present(&beneficiary.address).is_none() {
        return false;
    }
    if fiat {
        present(&beneficiary.account_number)
            .is_some_and(|number| crate::fiat::digits(number) == crate::fiat::digits(destination))
    } else {
        present(&beneficiary.wallet_address).is_some_and(|wallet| wallet == destination.trim())
    }
}

/// Originator record sealed with `PII_KEY` at request time: name and address from the approved
/// profile, plus the destination.
pub async fn originator_record<'e, E>(
    executor: E,
    account_id: uuid::Uuid,
    destination: &str,
) -> Result<Option<serde_json::Value>>
where
    E: Executor<'e, Database = Postgres>,
{
    let Ok(keys) = crate::kyc::keys() else {
        return Ok(None);
    };
    let rows = sqlx::query(
        r#"
        SELECT pa.field, pa.ciphertext
        FROM accounts a
        JOIN party_attributes pa ON pa.party_id = a.party_id
        WHERE a.id = $1
          AND pa.application_id = (
              SELECT k.id FROM kyc_applications k
              WHERE k.account_id = a.id AND k.decision = 'approved'
              ORDER BY k.submitted_at DESC LIMIT 1
          )
          AND pa.field IN ('full_name', 'legal_name', 'address')
        "#,
    )
    .bind(account_id)
    .fetch_all(executor)
    .await?;
    let mut record = serde_json::Map::new();
    for row in rows {
        let field: String = row.try_get("field")?;
        let ciphertext: Vec<u8> = row.try_get("ciphertext")?;
        let value = keys.open_string(&ciphertext)?;
        let key = if field == "legal_name" {
            "full_name".to_string()
        } else {
            field
        };
        record.insert(key, serde_json::Value::String(value));
    }
    record.insert(
        "destination".to_string(),
        serde_json::Value::String(destination.to_string()),
    );
    Ok(Some(serde_json::Value::Object(record)))
}

/// `price_mark_insert`: VND per atom of `token`, as `numerator / denominator`. Insert only.
pub async fn insert_price_mark(
    db: &crate::db::Db,
    token: &str,
    numerator: u128,
    denominator: u128,
    effective_at: chrono::DateTime<chrono::Utc>,
    actor: uuid::Uuid,
) -> Result<uuid::Uuid> {
    sqlx::query_scalar(
        "INSERT INTO price_marks (venue_id, token_ticker, vnd_numerator, vnd_denominator, effective_at, created_by)
         VALUES ($1, $2, $3::numeric, $4::numeric, $5, $6) RETURNING id",
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(numerator.to_string())
    .bind(denominator.to_string())
    .bind(effective_at)
    .bind(actor)
    .fetch_one(&db.postgres)
    .await
    .map_err(crate::errors::ExchangeError::from_raised)
}

/// `fx_rate_insert`: VND per USD as `numerator / denominator`. Insert only.
pub async fn insert_fx_rate(
    db: &crate::db::Db,
    numerator: u128,
    denominator: u128,
    effective_at: chrono::DateTime<chrono::Utc>,
) -> Result<uuid::Uuid> {
    sqlx::query_scalar(
        "INSERT INTO fx_rates (venue_id, pair, vnd_per_usd_numerator, vnd_per_usd_denominator, effective_at)
         VALUES ($1, 'USDVND', $2::numeric, $3::numeric, $4) RETURNING id",
    )
    .bind(crate::venue::id())
    .bind(numerator.to_string())
    .bind(denominator.to_string())
    .bind(effective_at)
    .fetch_one(&db.postgres)
    .await
    .map_err(crate::errors::ExchangeError::from_raised)
}
