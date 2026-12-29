//! Custody addresses. A deposit address belongs to one account, one asset, one venue.

use std::collections::HashMap;

use sqlx::{Executor, Postgres, Row};
use uuid::Uuid;

use super::{adapter, policy};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::domain::{Account, AccountStatus};

#[derive(Debug, Clone)]
pub struct CustodyAddress {
    pub id: Uuid,
    pub tier: String,
    pub address: String,
    pub account_id: Option<Uuid>,
    pub memo: Option<String>,
    pub active: bool,
    pub book: String,
}

pub async fn custody_addresses<'e, E>(
    executor: E,
    venue_id: &str,
    token: &str,
) -> Result<HashMap<String, CustodyAddress>>
where
    E: Executor<'e, Database = Postgres>,
{
    let rows = sqlx::query(
        "SELECT id, tier::TEXT AS tier, address, account_id, memo, active, book::TEXT AS book
         FROM custody_addresses WHERE venue_id = $1 AND token_ticker = $2",
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(executor)
    .await?;
    let mut map = HashMap::with_capacity(rows.len());
    for row in rows {
        let address = CustodyAddress {
            id: row.try_get("id")?,
            tier: row.try_get("tier")?,
            address: row.try_get("address")?,
            account_id: row.try_get("account_id")?,
            memo: row.try_get("memo")?,
            active: row.try_get("active")?,
            book: row.try_get("book")?,
        };
        map.insert(address.address.clone(), address);
    }
    Ok(map)
}

/// The active operating address (no owner) of a tier.
pub async fn operating_address<'e, E>(
    executor: E,
    venue_id: &str,
    token: &str,
    tier: &str,
) -> Result<Option<String>>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query_scalar(
        "SELECT address FROM custody_addresses
         WHERE venue_id = $1 AND token_ticker = $2 AND tier = $3::wallet_tier AND account_id IS NULL AND active
           AND book = 'client'
         ORDER BY created_at LIMIT 1",
    )
    .bind(venue_id)
    .bind(token)
    .bind(tier)
    .fetch_optional(executor)
    .await?)
}

/// `sim1` + 32 hex of SHA-256 over venue, account, token and a counter. Not a mainnet address.
pub fn sim_address(venue_id: &str, account_id: Uuid, token: &str, index: i64) -> String {
    let digest = super::sha256_hex(format!("{venue_id}:{account_id}:{token}:{index}").as_bytes());
    format!("sim1{}", &digest[..32])
}

fn sim_memo(address: &str) -> String {
    let digest = super::sha256_hex(format!("memo:{address}").as_bytes());
    let number = u64::from_str_radix(&digest[..12], 16).unwrap_or(0) % 10_000_000_000;
    format!("{number:010}")
}

/// Return the active address of the account for the token, or issue a new one.
pub async fn deposit_address(db: &Db, account: &Account, token: &str) -> Result<CustodyAddress> {
    if account.status != AccountStatus::Approved {
        return Err(ExchangeError::AccountNotApproved);
    }
    let venue_id = crate::venue::id();
    let policy = policy::effective_policy(&db.postgres, venue_id, token)
        .await?
        .ok_or(ExchangeError::CustodyDisabled)?;
    let declaration = adapter::Declaration::of(&policy)?;
    let chain = declaration.adapter()?;
    let mut tx = db.begin_transaction().await?;
    sqlx::query("SELECT id FROM accounts WHERE id = $1 FOR UPDATE")
        .bind(account.id)
        .execute(&mut *tx)
        .await?;
    let existing = sqlx::query(
        "SELECT id, tier::TEXT AS tier, address, account_id, memo, active FROM custody_addresses
         WHERE venue_id = $1 AND token_ticker = $2 AND account_id = $3 AND active",
    )
    .bind(venue_id)
    .bind(token)
    .bind(account.id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(row) = existing {
        tx.commit().await?;
        return Ok(CustodyAddress {
            id: row.try_get("id")?,
            tier: row.try_get("tier")?,
            address: row.try_get("address")?,
            account_id: row.try_get("account_id")?,
            memo: row.try_get("memo")?,
            active: row.try_get("active")?,
            book: "client".to_string(),
        });
    }
    let issued: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM custody_addresses WHERE venue_id = $1 AND token_ticker = $2 AND account_id = $3",
    )
    .bind(venue_id)
    .bind(token)
    .bind(account.id)
    .fetch_one(&mut *tx)
    .await?;
    // A real address can receive funds at once, so it waits until custody of the token is open.
    let (master, key_path) = if declaration.family.is_real() {
        if policy::controls(&mut *tx, venue_id, token).await?.is_none() {
            return Err(ExchangeError::CustodyDisabled);
        }
        // Funds sent before the scan has a starting block would never be seen.
        let watching: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM chain_source_tips t JOIN chain_sources s ON s.id = t.source_id
             WHERE s.venue_id = $1 AND s.token_ticker = $2)",
        )
        .bind(venue_id)
        .bind(token)
        .fetch_one(&mut *tx)
        .await?;
        if !watching {
            return Err(ExchangeError::CustodyIncomplete);
        }
        let path = adapter::keys::KeyPath::Deposit {
            account: account.id,
            index: u32::try_from(issued).map_err(|_| ExchangeError::CustodyIncomplete)?,
        };
        (
            Some(adapter::keys::require(&mut *tx).await?),
            Some(path.to_string()),
        )
    } else {
        (None, None)
    };
    let address = chain
        .issue_deposit_address(
            &declaration,
            master.as_ref(),
            venue_id,
            token,
            account.id,
            issued,
        )
        .ok_or(ExchangeError::CustodyIncomplete)?;
    if declaration.family.is_real()
        && !adapter::matches_pattern(&mut *tx, &policy.address_pattern, &address).await?
    {
        return Err(ExchangeError::CustodyIncomplete);
    }
    let memo = policy.requires_memo.then(|| sim_memo(&address));
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO custody_addresses (venue_id, token_ticker, tier, address, account_id, memo, key_path)
         VALUES ($1, $2, 'hot', $3, $4, $5, $6) RETURNING id",
    )
    .bind(venue_id)
    .bind(token)
    .bind(&address)
    .bind(account.id)
    .bind(&memo)
    .bind(&key_path)
    .fetch_one(&mut *tx)
    .await
    .map_err(ExchangeError::from_raised)?;
    tx.commit().await?;
    Ok(CustodyAddress {
        id,
        tier: "hot".to_string(),
        address,
        account_id: Some(account.id),
        memo,
        active: true,
        book: "client".to_string(),
    })
}
