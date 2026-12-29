//! Asset policies, the per-asset gate flags, and the database functions that change them.

use chrono::{DateTime, Utc};
use sqlx::postgres::PgRow;
use sqlx::{Executor, Postgres, Row, Transaction};
use uuid::Uuid;

use super::atoms;
use crate::db::Db;
use crate::errors::{ExchangeError, Result};

#[derive(Debug, Clone)]
pub struct AssetPolicy {
    pub id: Uuid,
    pub venue_id: String,
    pub token_ticker: String,
    pub confirmations_credit: i64,
    pub confirmations_final: i64,
    pub dust_atoms: u128,
    pub min_withdrawal_atoms: u128,
    pub gas_atoms: u128,
    pub hot_per_tx: u128,
    pub hot_daily: u128,
    pub warm_per_tx: u128,
    pub warm_daily: u128,
    pub account_per_tx: u128,
    pub account_daily: u128,
    pub recon_tolerance_atoms: u128,
    pub recon_max_age_seconds: i64,
    pub requires_memo: bool,
    pub address_pattern: String,
    pub min_sources: usize,
    pub network: String,
    pub network_id: String,
    pub contract: Option<String>,
}

const POLICY_COLUMNS: &str = r#"
    id, venue_id, token_ticker, confirmations_credit, confirmations_final,
    dust_atoms::TEXT AS dust_atoms, min_withdrawal_atoms::TEXT AS min_withdrawal_atoms,
    gas_atoms::TEXT AS gas_atoms, hot_per_tx::TEXT AS hot_per_tx, hot_daily::TEXT AS hot_daily,
    warm_per_tx::TEXT AS warm_per_tx, warm_daily::TEXT AS warm_daily,
    account_per_tx::TEXT AS account_per_tx, account_daily::TEXT AS account_daily,
    recon_tolerance_atoms::TEXT AS recon_tolerance_atoms, recon_max_age_seconds,
    requires_memo, address_pattern, min_sources,
    network::TEXT AS network, network_id, contract
"#;

fn policy_from_row(row: &PgRow) -> Result<AssetPolicy> {
    Ok(AssetPolicy {
        id: row.try_get("id")?,
        venue_id: row.try_get("venue_id")?,
        token_ticker: row.try_get("token_ticker")?,
        confirmations_credit: i64::from(row.try_get::<i32, _>("confirmations_credit")?),
        confirmations_final: i64::from(row.try_get::<i32, _>("confirmations_final")?),
        dust_atoms: atoms(row, "dust_atoms")?,
        min_withdrawal_atoms: atoms(row, "min_withdrawal_atoms")?,
        gas_atoms: atoms(row, "gas_atoms")?,
        hot_per_tx: atoms(row, "hot_per_tx")?,
        hot_daily: atoms(row, "hot_daily")?,
        warm_per_tx: atoms(row, "warm_per_tx")?,
        warm_daily: atoms(row, "warm_daily")?,
        account_per_tx: atoms(row, "account_per_tx")?,
        account_daily: atoms(row, "account_daily")?,
        recon_tolerance_atoms: atoms(row, "recon_tolerance_atoms")?,
        recon_max_age_seconds: i64::from(row.try_get::<i32, _>("recon_max_age_seconds")?),
        requires_memo: row.try_get("requires_memo")?,
        address_pattern: row.try_get("address_pattern")?,
        min_sources: row.try_get::<i32, _>("min_sources")?.max(0) as usize,
        network: row.try_get("network")?,
        network_id: row.try_get("network_id")?,
        contract: row.try_get("contract")?,
    })
}

/// The row with the greatest `effective_at` not after now.
pub async fn effective_policy<'e, E>(
    executor: E,
    venue_id: &str,
    token: &str,
) -> Result<Option<AssetPolicy>>
where
    E: Executor<'e, Database = Postgres>,
{
    let sql = format!(
        "SELECT {POLICY_COLUMNS} FROM asset_policies
         WHERE venue_id = $1 AND token_ticker = $2 AND effective_at <= CURRENT_TIMESTAMP
         ORDER BY effective_at DESC LIMIT 1"
    );
    let row = sqlx::query(&sql)
        .bind(venue_id)
        .bind(token)
        .fetch_optional(executor)
        .await?;
    row.as_ref().map(policy_from_row).transpose()
}

/// Tokens of the venue with a policy in effect, in ticker order.
pub async fn policy_tokens(db: &Db, venue_id: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT token_ticker FROM asset_policies
         WHERE venue_id = $1 AND effective_at <= CURRENT_TIMESTAMP ORDER BY token_ticker",
    )
    .bind(venue_id)
    .fetch_all(&db.postgres)
    .await?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetControls {
    pub withdrawals_enabled: bool,
    pub credits_enabled: bool,
}

pub async fn controls<'e, E>(
    executor: E,
    venue_id: &str,
    token: &str,
) -> Result<Option<AssetControls>>
where
    E: Executor<'e, Database = Postgres>,
{
    let row = sqlx::query(
        "SELECT withdrawals_enabled, credits_enabled FROM asset_controls WHERE venue_id = $1 AND token_ticker = $2",
    )
    .bind(venue_id)
    .bind(token)
    .fetch_optional(executor)
    .await?;
    row.map(|row| {
        Ok(AssetControls {
            withdrawals_enabled: row.try_get("withdrawals_enabled")?,
            credits_enabled: row.try_get("credits_enabled")?,
        })
    })
    .transpose()
}

pub async fn system_staff<'e, E>(executor: E, venue_id: &str) -> Result<Uuid>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar::<_, Option<Uuid>>("SELECT system_staff_id($1)")
        .bind(venue_id)
        .fetch_one(executor)
        .await?
        .ok_or_else(|| ExchangeError::Internal(format!("venue {venue_id} has no system staff")))
}

pub struct NewAssetPolicy {
    pub token_ticker: String,
    pub confirmations_credit: i32,
    pub confirmations_final: i32,
    pub dust_atoms: u128,
    pub min_withdrawal_atoms: u128,
    pub gas_atoms: u128,
    pub hot_per_tx: u128,
    pub hot_daily: u128,
    pub warm_per_tx: u128,
    pub warm_daily: u128,
    pub account_per_tx: u128,
    pub account_daily: u128,
    pub recon_tolerance_atoms: u128,
    pub recon_max_age_seconds: i32,
    pub requires_memo: bool,
    pub address_pattern: String,
    pub min_sources: i32,
    pub announced_at: DateTime<Utc>,
    pub effective_at: DateTime<Utc>,
    pub opening: bool,
    pub created_by: Uuid,
    pub network: String,
    pub network_id: String,
    pub contract: Option<String>,
}

/// Insert-only. The notice rules live in the `asset_policies_notice` trigger.
pub async fn insert_asset_policy(db: &Db, policy: &NewAssetPolicy) -> Result<Uuid> {
    let declaration = super::adapter::declare(
        db,
        &policy.token_ticker,
        Some(&policy.network),
        Some(&policy.network_id),
        policy.contract.as_deref(),
        &policy.address_pattern,
    )
    .await?;
    sqlx::query_scalar(
        r#"
        INSERT INTO asset_policies (
            venue_id, token_ticker, confirmations_credit, confirmations_final, dust_atoms,
            min_withdrawal_atoms, gas_atoms, hot_per_tx, hot_daily, warm_per_tx, warm_daily,
            account_per_tx, account_daily, recon_tolerance_atoms, recon_max_age_seconds,
            requires_memo, address_pattern, min_sources, announced_at, effective_at, opening, created_by,
            network, network_id, contract
        )
        VALUES ($1, $2, $3, $4, $5::numeric, $6::numeric, $7::numeric, $8::numeric, $9::numeric,
                $10::numeric, $11::numeric, $12::numeric, $13::numeric, $14::numeric, $15, $16, $17,
                $18, $19, $20, $21, $22, $23::asset_network, $24, $25)
        RETURNING id
        "#,
    )
    .bind(crate::venue::id())
    .bind(&policy.token_ticker)
    .bind(policy.confirmations_credit)
    .bind(policy.confirmations_final)
    .bind(policy.dust_atoms.to_string())
    .bind(policy.min_withdrawal_atoms.to_string())
    .bind(policy.gas_atoms.to_string())
    .bind(policy.hot_per_tx.to_string())
    .bind(policy.hot_daily.to_string())
    .bind(policy.warm_per_tx.to_string())
    .bind(policy.warm_daily.to_string())
    .bind(policy.account_per_tx.to_string())
    .bind(policy.account_daily.to_string())
    .bind(policy.recon_tolerance_atoms.to_string())
    .bind(policy.recon_max_age_seconds)
    .bind(policy.requires_memo)
    .bind(&policy.address_pattern)
    .bind(policy.min_sources)
    .bind(policy.announced_at)
    .bind(policy.effective_at)
    .bind(policy.opening)
    .bind(policy.created_by)
    .bind(declaration.family.as_str())
    .bind(&declaration.network_id)
    .bind(declaration.contract.as_deref())
    .fetch_one(&db.postgres)
    .await
    .map_err(ExchangeError::from_raised)
}

pub async fn insert_chain_source(db: &Db, token: &str, name: &str) -> Result<Uuid> {
    insert_chain_source_rpc(db, token, name, None).await
}

pub async fn insert_chain_source_rpc(
    db: &Db,
    token: &str,
    name: &str,
    rpc_url: Option<&str>,
) -> Result<Uuid> {
    if let Some(url) = rpc_url {
        super::adapter::rpc::check_url(url)?;
    }
    Ok(sqlx::query_scalar(
        "INSERT INTO chain_sources (venue_id, token_ticker, name, rpc_url) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(name)
    .bind(rpc_url)
    .fetch_one(&db.postgres)
    .await?)
}

/// Operating address (no owner) of one tier.
pub async fn insert_operating_address(
    db: &Db,
    token: &str,
    tier: &str,
    address: &str,
) -> Result<Uuid> {
    let (address, key_path) =
        super::adapter::accept_operating_address(db, token, tier, address).await?;
    sqlx::query_scalar(
        "INSERT INTO custody_addresses (venue_id, token_ticker, tier, address, key_path)
         VALUES ($1, $2, $3::wallet_tier, $4, $5) RETURNING id",
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(tier)
    .bind(address)
    .bind(key_path)
    .fetch_one(&db.postgres)
    .await
    .map_err(ExchangeError::from_raised)
}

/// `enable_custody`: opens credits and withdrawals of a fully configured asset.
pub async fn enable_custody(db: &Db, token: &str, actor: Uuid) -> Result<()> {
    sqlx::query("SELECT enable_custody($1, $2, $3)")
        .bind(crate::venue::id())
        .bind(token)
        .bind(actor)
        .execute(&db.postgres)
        .await
        .map_err(ExchangeError::from_raised)?;
    Ok(())
}

/// `enable_fiat`: opens the VND gateway once the three bank accounts exist.
pub async fn enable_fiat(db: &Db, actor: Uuid) -> Result<()> {
    sqlx::query("SELECT enable_fiat($1, $2)")
        .bind(crate::venue::id())
        .bind(actor)
        .execute(&db.postgres)
        .await
        .map_err(ExchangeError::from_raised)?;
    Ok(())
}

/// `halt_clear`: needs a clean reconciliation newer than the halt and a non-system actor.
/// Two reconciliation staff. The one-actor SQL function stays for the database superuser
/// and is not granted to `exchange_ops`.
pub async fn halt_clear(db: &Db, token: &str, actor_a: Uuid, actor_b: Uuid) -> Result<()> {
    sqlx::query("SELECT halt_clear($1, $2, $3, $4)")
        .bind(crate::venue::id())
        .bind(token)
        .bind(actor_a)
        .bind(actor_b)
        .execute(&db.postgres)
        .await
        .map_err(ExchangeError::from_raised)?;
    Ok(())
}

/// Close withdrawals (and credits when asked) of one asset, as the venue's system staff.
/// A no-op row is not written when the asked flags are already closed.
pub async fn record_halt(
    tx: &mut Transaction<'_, Postgres>,
    token: &str,
    halt_credits: bool,
    reason: &str,
) -> Result<()> {
    let venue_id = crate::venue::id();
    let Some(current) = controls(&mut **tx, venue_id, token).await? else {
        return Ok(());
    };
    if !current.withdrawals_enabled && (!halt_credits || !current.credits_enabled) {
        return Ok(());
    }
    sqlx::query("SELECT record_halt($1, $2, $3, $4)")
        .bind(venue_id)
        .bind(token)
        .bind(halt_credits)
        .bind(reason)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
