//! Withdrawal requests (spec C 8 and 10.3). Gates 1 to 7 write nothing; gate 8 locks the balance
//! and inserts the request in one transaction. The engine is never called.

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::beneficiary;
use super::chain;
use super::notify;
use super::policy::{self, AssetPolicy};
use crate::db::ledger::{lock_balance_projection, LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::api::{ApiBeneficiary, WithdrawalPreviewResponse};
use crate::models::domain::{Account, AccountStatus, InvestorClass};

const VND: &str = "VND";

/// Statuses whose amount stays in `client_locked` (spec C 5.4).
pub const LOCKED_STATUSES: [&str; 6] = [
    "requested",
    "awaiting_approval",
    "needs_liquidity",
    "approved",
    "signed",
    "dead",
];
/// Statuses the customer may cancel.
pub const CANCELLABLE: [&str; 4] = [
    "requested",
    "awaiting_approval",
    "needs_liquidity",
    "approved",
];

#[derive(Debug, Clone)]
pub struct WithdrawalInput {
    pub command_id: Uuid,
    pub token: String,
    pub amount: String,
    pub destination: String,
    pub purpose: Option<String>,
    pub beneficiary: Option<ApiBeneficiary>,
}

#[derive(Debug, Clone, Default)]
pub struct Origin {
    pub device_id: Option<Uuid>,
    pub client_ip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withdrawal {
    pub id: Uuid,
    pub command_id: Uuid,
    pub account_id: Uuid,
    pub token_ticker: String,
    pub amount: u128,
    pub destination: String,
    pub status: String,
    pub tier: Option<String>,
    pub tx_hash: Option<String>,
    pub created_at: DateTime<Utc>,
}

const SELECT: &str = r#"
    SELECT w.id, w.command_id, w.account_id, w.token_ticker, w.amount::TEXT AS amount, w.destination,
           w.status::TEXT AS status, w.tier::TEXT AS tier, w.created_at,
           (SELECT a.tx_hash FROM withdrawal_attempts a WHERE a.withdrawal_id = w.id AND a.tx_hash IS NOT NULL
            ORDER BY a.nonce DESC LIMIT 1) AS tx_hash
    FROM withdrawal_requests w
"#;

fn from_row(row: &sqlx::postgres::PgRow) -> Result<Withdrawal> {
    Ok(Withdrawal {
        id: row.try_get("id")?,
        command_id: row.try_get("command_id")?,
        account_id: row.try_get("account_id")?,
        token_ticker: row.try_get("token_ticker")?,
        amount: super::atoms(row, "amount")?,
        destination: row.try_get("destination")?,
        status: row.try_get("status")?,
        tier: row.try_get("tier")?,
        tx_hash: row.try_get("tx_hash")?,
        created_at: row.try_get("created_at")?,
    })
}

pub async fn get(db: &Db, id: Uuid) -> Result<Option<Withdrawal>> {
    let row = sqlx::query(&format!("{SELECT} WHERE w.id = $1"))
        .bind(id)
        .fetch_optional(&db.postgres)
        .await?;
    row.as_ref().map(from_row).transpose()
}

pub async fn list(db: &Db, account_id: Uuid) -> Result<Vec<Withdrawal>> {
    let rows = sqlx::query(&format!(
        "{SELECT} WHERE w.account_id = $1 AND w.venue_id = $2 ORDER BY w.created_at DESC"
    ))
    .bind(account_id)
    .bind(crate::venue::id())
    .fetch_all(&db.postgres)
    .await?;
    rows.iter().map(from_row).collect()
}

async fn lock_request(tx: &mut Transaction<'_, Postgres>, id: Uuid) -> Result<Option<Withdrawal>> {
    let row = sqlx::query(&format!("{SELECT} WHERE w.id = $1 FOR UPDATE OF w"))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?;
    row.as_ref().map(from_row).transpose()
}

pub(crate) async fn set_status(
    tx: &mut Transaction<'_, Postgres>,
    request: &mut Withdrawal,
    status: &str,
    tier: Option<&str>,
) -> Result<()> {
    sqlx::query("UPDATE withdrawal_requests SET status = $2::withdrawal_status, tier = COALESCE($3::wallet_tier, tier) WHERE id = $1")
        .bind(request.id)
        .bind(status)
        .bind(tier)
        .execute(&mut **tx)
        .await?;
    request.status = status.to_string();
    if let Some(tier) = tier {
        request.tier = Some(tier.to_string());
    }
    notify::notify(
        tx,
        request.account_id,
        notify::event(
            "withdrawal",
            request.id,
            &request.token_ticker,
            request.amount,
            status,
            request.tx_hash.as_deref(),
        ),
    )
    .await
}

fn cash_books(house: bool) -> (LedgerAccount, LedgerAccount) {
    if house {
        (LedgerAccount::House, LedgerAccount::HouseLocked)
    } else {
        (LedgerAccount::ClientAvailable, LedgerAccount::ClientLocked)
    }
}

/// `withdrawal_release`: the lock goes back to `available`.
pub(crate) async fn release(
    db: &Db,
    tx: &mut Transaction<'_, Postgres>,
    request: &Withdrawal,
) -> Result<()> {
    let house: bool = sqlx::query_scalar("SELECT kind = 'house' FROM accounts WHERE id = $1")
        .bind(request.account_id)
        .fetch_one(&mut **tx)
        .await?;
    let (available, locked) = cash_books(house);
    db.post_ledger(
        tx,
        Uuid::new_v4(),
        Uuid::new_v4(),
        "withdrawal_release",
        &[
            LedgerLine::debit(
                locked,
                Some(request.account_id),
                &request.token_ticker,
                request.amount,
            )
            .with_withdrawal(request.id),
            LedgerLine::credit(
                available,
                Some(request.account_id),
                &request.token_ticker,
                request.amount,
            )
            .with_withdrawal(request.id),
        ],
    )
    .await
}

struct Gated {
    amount: u128,
    destination: String,
    policy: Option<AssetPolicy>,
    destination_hmac: Option<Vec<u8>>,
    purpose: Option<String>,
}

fn parse_amount(raw: &str) -> Result<u128> {
    let raw = raw.trim();
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ExchangeError::InvalidAmount);
    }
    let amount: u128 = raw.parse().map_err(|_| ExchangeError::InvalidAmount)?;
    if amount == 0 {
        return Err(ExchangeError::InvalidAmount);
    }
    Ok(amount)
}

/// Gates 2 to 7 of spec C 8.2. Nothing is written.
async fn gate(db: &Db, account: &Account, input: &WithdrawalInput) -> Result<Gated> {
    let venue_id = crate::venue::id();
    if account.status != AccountStatus::Approved {
        return Err(ExchangeError::AccountNotApproved);
    }
    let token = input.token.trim();
    let fiat = token == VND;
    let policy = if fiat {
        let controls = policy::controls(&db.postgres, venue_id, VND)
            .await?
            .ok_or(ExchangeError::FiatDisabled)?;
        if !controls.withdrawals_enabled {
            return Err(ExchangeError::ReconHalt);
        }
        None
    } else {
        let policy = policy::effective_policy(&db.postgres, venue_id, token)
            .await?
            .ok_or(ExchangeError::CustodyDisabled)?;
        let controls = policy::controls(&db.postgres, venue_id, token)
            .await?
            .ok_or(ExchangeError::CustodyDisabled)?;
        if !controls.withdrawals_enabled {
            return Err(ExchangeError::ReconHalt);
        }
        Some(policy)
    };

    let amount = parse_amount(&input.amount)?;
    if let Some(policy) = &policy {
        if amount < policy.min_withdrawal_atoms {
            return Err(ExchangeError::InvalidAmount);
        }
        if amount > policy.account_per_tx {
            return Err(ExchangeError::LimitExceeded);
        }
    }

    let mut destination = input.destination.trim().to_string();
    let mut canonical = destination.clone();
    let mut destination_hmac = None;
    let mut purpose = None;
    if let Some(policy) = &policy {
        let matches: bool = sqlx::query_scalar("SELECT $1 ~ $2")
            .bind(&destination)
            .bind(&policy.address_pattern)
            .fetch_one(&db.postgres)
            .await
            .map_err(|_| ExchangeError::AddressInvalid)?;
        if !matches {
            return Err(ExchangeError::AddressInvalid);
        }
        if policy.network != "sim" {
            use super::adapter::{bitcoin, Declaration, Family};
            let declaration = Declaration::of(policy)?;
            canonical = declaration
                .adapter()?
                .validate_address(&declaration, &destination)
                .ok_or(ExchangeError::AddressInvalid)?;
            if declaration.contract.as_deref() == Some(canonical.as_str()) {
                return Err(ExchangeError::AddressInvalid);
            }
            if declaration.family == Family::Bitcoin && amount < u128::from(bitcoin::DUST) {
                return Err(ExchangeError::InvalidAmount);
            }
        }
        let ours: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM custody_addresses WHERE venue_id = $1 AND token_ticker = $2 AND address = $3)",
        )
        .bind(venue_id)
        .bind(token)
        .bind(&canonical)
        .fetch_one(&db.postgres)
        .await?;
        if ours {
            return Err(ExchangeError::AddressBlocked);
        }
    } else {
        let text = input.purpose.as_deref().map(str::trim).unwrap_or_default();
        if text.is_empty() || text.chars().count() > 140 {
            return Err(ExchangeError::PurposeRequired);
        }
        purpose = Some(text.to_string());
        let keys = crate::kyc::keys()?;
        destination = crate::fiat::digits(&destination);
        let wanted = crate::fiat::account_hmac(&keys, &destination);
        if account.investor_class == Some(InvestorClass::Foreign) {
            let dedicated = crate::fiat::ensure_dedicated(db, &keys, account).await?;
            if dedicated.account_hmac != wanted {
                return Err(ExchangeError::DedicatedAccountInvalid);
            }
        } else {
            let linked = crate::fiat::bank_accounts(db, &keys, account.id).await?;
            if !linked
                .iter()
                .any(|row| row.kind == "linked" && row.account_hmac == wanted)
            {
                return Err(ExchangeError::AddressInvalid);
            }
        }
        destination_hmac = Some(wanted);
    }

    let valuation = beneficiary::valuation(&db.postgres, venue_id, token, amount).await?;
    if valuation.required && !beneficiary::complete(input.beneficiary.as_ref(), &destination, fiat)
    {
        return Err(ExchangeError::BeneficiaryRequired);
    }
    if account.kind == "house" {
        let client_dest: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM custody_addresses
                WHERE venue_id = $1 AND book = 'client' AND address IN ($2, $3)
            )",
        )
        .bind(venue_id)
        .bind(&destination)
        .bind(&canonical)
        .fetch_one(&db.postgres)
        .await?;
        let allowed: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM house_beneficiaries WHERE venue_id = $1 AND address = $2
            )",
        )
        .bind(venue_id)
        .bind(&destination)
        .fetch_one(&db.postgres)
        .await?;
        if client_dest || !allowed {
            return Err(ExchangeError::HouseToClient);
        }
    } else {
        let house_dest: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM custody_addresses
                WHERE venue_id = $1 AND book = 'house' AND address IN ($2, $3)
            )",
        )
        .bind(venue_id)
        .bind(&destination)
        .bind(&canonical)
        .fetch_one(&db.postgres)
        .await?;
        if house_dest {
            return Err(ExchangeError::ClientToHouse);
        }
    }

    if let Some(policy) = &policy {
        let today: String = sqlx::query_scalar(
            r#"
            SELECT COALESCE(SUM(amount), 0)::TEXT FROM withdrawal_requests
            WHERE account_id = $1 AND token_ticker = $2
              AND status NOT IN ('cancelled', 'rejected')
              AND (created_at AT TIME ZONE 'UTC')::date = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date
            "#,
        )
        .bind(account.id)
        .bind(token)
        .fetch_one(&db.postgres)
        .await?;
        let today: u128 = today.parse().unwrap_or(u128::MAX);
        if today.saturating_add(amount) > policy.account_daily {
            return Err(ExchangeError::LimitExceeded);
        }
    }
    Ok(Gated {
        amount,
        destination,
        policy,
        destination_hmac,
        purpose,
    })
}

/// Create a withdrawal. Replaying the same `command_id` with the same body returns the first request.
pub async fn request(
    db: &Db,
    account: &Account,
    input: &WithdrawalInput,
    origin: &Origin,
) -> Result<Withdrawal> {
    let venue_id = crate::venue::id();
    if let Some(existing) = by_command(db, input.command_id).await? {
        return same_body(existing, account, input);
    }
    if crate::venue::is_vn() && (origin.device_id.is_none() || origin.client_ip.is_none()) {
        return Err(ExchangeError::ClientIpRequired);
    }
    let gated = gate(db, account, input).await?;
    let token = input.token.trim();

    let mut tx = db.begin_transaction().await?;
    let balance = lock_balance_projection(&mut tx, account.id, token).await?;
    if let Some(existing) = by_command_tx(&mut tx, input.command_id).await? {
        tx.rollback().await?;
        return same_body(existing, account, input);
    }
    if balance.available < gated.amount {
        return Err(ExchangeError::InsufficientBalance {
            token_ticker: token.to_string(),
            required: gated.amount,
        });
    }
    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO withdrawal_requests (venue_id, account_id, token_ticker, amount, destination, status, command_id,
                                         device_id, client_ip, purpose)
        VALUES ($1, $2, $3, $4::numeric, $5, 'requested', $6, $7, $8, $9)
        RETURNING id
        "#,
    )
    .bind(venue_id)
    .bind(account.id)
    .bind(token)
    .bind(gated.amount.to_string())
    .bind(&gated.destination)
    .bind(input.command_id)
    .bind(origin.device_id)
    .bind(&origin.client_ip)
    .bind(&gated.purpose)
    .fetch_one(&mut *tx)
    .await?;
    let (available, locked) = cash_books(account.kind == "house");
    db.post_ledger(
        &mut tx,
        Uuid::new_v4(),
        input.command_id,
        "withdrawal_lock",
        &[
            LedgerLine::debit(available, Some(account.id), token, gated.amount).with_withdrawal(id),
            LedgerLine::credit(locked, Some(account.id), token, gated.amount).with_withdrawal(id),
        ],
    )
    .await?;

    let mut beneficiary_stored = false;
    if let Ok(keys) = crate::kyc::keys() {
        if let Some(record) =
            beneficiary::originator_record(&db.postgres, account.id, &gated.destination).await?
        {
            insert_party(&mut tx, &keys, id, "originator", &record).await?;
        }
        if let Some(beneficiary) = &input.beneficiary {
            if beneficiary::complete(
                Some(beneficiary),
                &gated.destination,
                gated.policy.is_none(),
            ) {
                let record = serde_json::to_value(beneficiary)
                    .map_err(|error| ExchangeError::Internal(error.to_string()))?;
                insert_party(&mut tx, &keys, id, "beneficiary", &record).await?;
                beneficiary_stored = true;
            }
        }
    }
    if let (None, Some(destination_hmac), Some(purpose)) =
        (&gated.policy, &gated.destination_hmac, &gated.purpose)
    {
        sqlx::query(
            "INSERT INTO payment_instructions (withdrawal_id, reference_code, purpose, destination_account_hmac)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(payment_code(id))
        .bind(purpose)
        .bind(destination_hmac)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("INSERT INTO audit_log (actor_account_id, action, detail) VALUES ($1, 'withdrawal_requested', $2)")
        .bind(account.id)
        .bind(serde_json::json!({ "withdrawal_id": id, "status": "requested", "beneficiary_stored": beneficiary_stored }))
        .execute(&mut *tx)
        .await?;

    let mut request = lock_request(&mut tx, id).await?.expect("inserted request");
    route(db, &mut tx, gated.policy.as_ref(), &mut request).await?;
    if request.status == "requested" {
        notify::notify(
            &mut tx,
            account.id,
            notify::event("withdrawal", id, token, gated.amount, "requested", None),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(request)
}

/// Per-withdrawal payment reference, `WD` + 10 Crockford characters from the id.
pub fn payment_code(withdrawal_id: Uuid) -> String {
    const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut value = withdrawal_id.as_u128();
    let mut tail = String::with_capacity(10);
    for _ in 0..10 {
        tail.push(CROCKFORD[(value % 32) as usize] as char);
        value /= 32;
    }
    format!("WD{tail}")
}

async fn insert_party(
    tx: &mut Transaction<'_, Postgres>,
    keys: &crate::kyc::PiiKeys,
    withdrawal_id: Uuid,
    role: &str,
    record: &serde_json::Value,
) -> Result<()> {
    let plaintext =
        serde_json::to_vec(record).map_err(|error| ExchangeError::Internal(error.to_string()))?;
    sqlx::query(
        "INSERT INTO transfer_parties (withdrawal_id, role, ciphertext) VALUES ($1, $2, $3)",
    )
    .bind(withdrawal_id)
    .bind(role)
    .bind(keys.seal(&plaintext)?)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn by_command(db: &Db, command_id: Uuid) -> Result<Option<Withdrawal>> {
    let row = sqlx::query(&format!(
        "{SELECT} WHERE w.venue_id = $1 AND w.command_id = $2"
    ))
    .bind(crate::venue::id())
    .bind(command_id)
    .fetch_optional(&db.postgres)
    .await?;
    row.as_ref().map(from_row).transpose()
}

async fn by_command_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
) -> Result<Option<Withdrawal>> {
    let row = sqlx::query(&format!(
        "{SELECT} WHERE w.venue_id = $1 AND w.command_id = $2"
    ))
    .bind(crate::venue::id())
    .bind(command_id)
    .fetch_optional(&mut **tx)
    .await?;
    row.as_ref().map(from_row).transpose()
}

fn same_body(
    existing: Withdrawal,
    account: &Account,
    input: &WithdrawalInput,
) -> Result<Withdrawal> {
    let destination = if input.token.trim() == VND {
        crate::fiat::digits(&input.destination)
    } else {
        input.destination.trim().to_string()
    };
    let same = existing.account_id == account.id
        && existing.token_ticker == input.token.trim()
        && parse_amount(&input.amount).ok() == Some(existing.amount)
        && existing.destination == destination;
    if same {
        Ok(existing)
    } else {
        Err(ExchangeError::CommandConflict)
    }
}

/// Hot wallet balance that is free for a new hot withdrawal: the smallest per-source live balance
/// of the `hot` addresses, less what approved, signed and broadcast hot requests still need.
pub async fn hot_liquidity(
    tx: &mut Transaction<'_, Postgres>,
    policy: &AssetPolicy,
) -> Result<u128> {
    let venue_id = crate::venue::id();
    let token = policy.token_ticker.as_str();
    let hot: std::collections::HashSet<String> = sqlx::query_scalar(
        "SELECT address FROM custody_addresses WHERE venue_id = $1 AND token_ticker = $2 AND tier = 'hot'",
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();
    let in_flight: std::collections::HashSet<String> = sqlx::query_scalar(
        r#"
        SELECT a.tx_hash FROM withdrawal_attempts a
        JOIN withdrawal_requests w ON w.id = a.withdrawal_id
        WHERE w.venue_id = $1 AND w.token_ticker = $2 AND w.status = 'broadcast' AND a.tx_hash IS NOT NULL
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();
    let observations = chain::observations(&mut **tx, venue_id, token).await?;
    let spends = chain::spends(&mut **tx, venue_id, token).await?;
    let mut per_source: std::collections::BTreeMap<Uuid, i128> = std::collections::BTreeMap::new();
    for observation in observations
        .iter()
        .filter(|o| o.live && hot.contains(&o.address))
    {
        *per_source.entry(observation.source_id).or_default() += observation.amount as i128;
    }
    for spend in spends
        .iter()
        .filter(|s| s.live && hot.contains(&s.address) && !in_flight.contains(&s.tx_hash))
    {
        *per_source.entry(spend.source_id).or_default() -= spend.amount as i128;
    }
    let available = if per_source.len() < policy.min_sources.max(1) {
        0
    } else {
        per_source.values().copied().min().unwrap_or(0)
    };
    let reserved: String = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(amount + $3::numeric), 0)::TEXT FROM withdrawal_requests
        WHERE venue_id = $1 AND token_ticker = $2 AND tier = 'hot' AND status IN ('approved', 'signed', 'broadcast')
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .bind(gas_in_token(policy).to_string())
    .fetch_one(&mut **tx)
    .await?;
    let reserved: i128 = reserved.parse().unwrap_or(i128::MAX);
    Ok(u128::try_from((available - reserved).max(0)).unwrap_or(0))
}

/// Fee taken from the asset itself. A contract token pays its fee in the chain's native coin.
fn gas_in_token(policy: &AssetPolicy) -> u128 {
    if policy.network == "evm" && policy.contract.is_some() {
        0
    } else {
        policy.gas_atoms
    }
}

/// Move a `requested` or `needs_liquidity` request on, inside the caller's transaction.
async fn route(
    db: &Db,
    tx: &mut Transaction<'_, Postgres>,
    policy: Option<&AssetPolicy>,
    request: &mut Withdrawal,
) -> Result<()> {
    let Some(policy) = policy else {
        if request.status == "requested" {
            set_status(tx, request, "approved", None).await?;
        }
        return Ok(());
    };
    if request.status == "requested" {
        let any_case = super::adapter::Declaration::of(policy)
            .is_ok_and(|declaration| declaration.ignores_case(&request.destination));
        let outcome: Option<String> = sqlx::query_scalar(
            "SELECT outcome::TEXT FROM address_screenings
             WHERE venue_id = $1 AND token_ticker = $2
               AND (address = $3 OR ($4 AND lower(address) = lower($3)))
             ORDER BY at DESC, id LIMIT 1",
        )
        .bind(crate::venue::id())
        .bind(&request.token_ticker)
        .bind(&request.destination)
        .bind(any_case)
        .fetch_optional(&mut **tx)
        .await?;
        match outcome.as_deref() {
            Some("clear") => {}
            Some("hit_sanctions") => {
                release(db, tx, request).await?;
                return set_status(tx, request, "rejected", None).await;
            }
            _ => return Ok(()),
        }
    } else if request.status != "needs_liquidity" {
        return Ok(());
    }

    if request.amount <= policy.hot_per_tx {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind(format!(
                "hot_liquidity:{}:{}",
                crate::venue::id(),
                policy.token_ticker
            ))
            .execute(&mut **tx)
            .await?;
        let free = hot_liquidity(tx, policy).await?;
        let needed = request.amount.saturating_add(gas_in_token(policy));
        if free >= needed {
            set_status(tx, request, "approved", Some("hot")).await
        } else if request.status != "needs_liquidity" {
            set_status(tx, request, "needs_liquidity", Some("hot")).await
        } else {
            Ok(())
        }
    } else if request.amount <= policy.warm_per_tx {
        set_status(tx, request, "awaiting_approval", Some("warm")).await
    } else {
        release(db, tx, request).await?;
        set_status(tx, request, "needs_cold", Some("cold")).await
    }
}

/// `custodyd`: re-route requests waiting for a screening row or for hot liquidity.
pub async fn advance(db: &Db, policy: &AssetPolicy) -> Result<()> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM withdrawal_requests
         WHERE venue_id = $1 AND token_ticker = $2 AND status IN ('requested', 'needs_liquidity') ORDER BY created_at",
    )
    .bind(crate::venue::id())
    .bind(&policy.token_ticker)
    .fetch_all(&db.postgres)
    .await?;
    for id in ids {
        let mut tx = db.begin_transaction().await?;
        if let Some(mut request) = lock_request(&mut tx, id).await? {
            route(db, &mut tx, Some(policy), &mut request).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

/// The owner cancels before signing. Signer and cancel lock the same row; one of them wins.
pub async fn cancel(db: &Db, account: &Account, id: Uuid) -> Result<Withdrawal> {
    let mut tx = db.begin_transaction().await?;
    let mut request = lock_request(&mut tx, id)
        .await?
        .ok_or(ExchangeError::Forbidden)?;
    if request.account_id != account.id {
        return Err(ExchangeError::Forbidden);
    }
    if request.status == "cancelled" {
        tx.commit().await?;
        return Ok(request);
    }
    if matches!(
        request.status.as_str(),
        "signed" | "broadcast" | "final" | "dead"
    ) {
        return Err(ExchangeError::WithdrawalSigned);
    }
    if !CANCELLABLE.contains(&request.status.as_str()) {
        return Err(ExchangeError::InvalidParameter {
            message: format!("a {} withdrawal cannot be cancelled", request.status),
        });
    }
    release(db, &mut tx, &request).await?;
    set_status(&mut tx, &mut request, "cancelled", None).await?;
    tx.commit().await?;
    Ok(request)
}

/// `POST /api/withdrawals/preview`: nothing is written.
pub async fn preview(db: &Db, token: &str, amount: &str) -> Result<WithdrawalPreviewResponse> {
    let venue_id = crate::venue::id();
    let amount = parse_amount(amount)?;
    let token = token.trim();
    let tier = if token == VND {
        None
    } else {
        let policy = policy::effective_policy(&db.postgres, venue_id, token)
            .await?
            .ok_or(ExchangeError::CustodyDisabled)?;
        Some(if amount <= policy.hot_per_tx {
            "hot"
        } else if amount <= policy.warm_per_tx {
            "warm"
        } else {
            "cold"
        })
    };
    let valuation = beneficiary::valuation(&db.postgres, venue_id, token, amount).await?;
    Ok(WithdrawalPreviewResponse {
        beneficiary_required: valuation.required,
        beneficiary_reason: valuation
            .missing_price
            .then(|| ExchangeError::NoVndPrice.error_code()),
        value_vnd: valuation.value_vnd.map(|value| value.to_string()),
        tier: tier.map(str::to_string),
        gas_payer: "venue".to_string(),
    })
}

/// One of the two warm approvals (`approve_withdrawal`).
pub async fn approve(db: &Db, id: Uuid, actor: Uuid) -> Result<String> {
    let mut tx = db.begin_transaction().await?;
    let status: String = sqlx::query_scalar("SELECT approve_withdrawal($1, $2)::TEXT")
        .bind(id)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(ExchangeError::from_raised)?;
    if status == "approved" {
        if let Some(request) = lock_request(&mut tx, id).await? {
            let event = notify::event(
                "withdrawal",
                id,
                &request.token_ticker,
                request.amount,
                &status,
                None,
            );
            notify::notify(&mut tx, request.account_id, event).await?;
        }
    }
    crate::assurance::insert_row(
        &mut *tx,
        "approval",
        "withdrawal_approve",
        &id.to_string(),
        &status,
        Some(&actor.to_string()),
    )
    .await?;
    tx.commit().await?;
    Ok(status)
}

async fn non_system_staff(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    account_id: Uuid,
) -> Result<()> {
    let row = sqlx::query(
        "SELECT venue_id, is_system, subject_account_id FROM staff_members WHERE id = $1",
    )
    .bind(actor)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ExchangeError::Forbidden)?;
    let venue_id: String = row.try_get("venue_id")?;
    let is_system: bool = row.try_get("is_system")?;
    let subject: Option<Uuid> = row.try_get("subject_account_id")?;
    if venue_id != crate::venue::id() || is_system {
        return Err(ExchangeError::Forbidden);
    }
    if subject == Some(account_id) {
        return Err(ExchangeError::SelfApproval);
    }
    Ok(())
}

/// Two different staff send a `dead` request again. Refused while any source still has the old hash.
pub async fn rebroadcast(db: &Db, id: Uuid, actor_a: Uuid, actor_b: Uuid) -> Result<Withdrawal> {
    if actor_a == actor_b {
        return Err(ExchangeError::SelfApproval);
    }
    let mut tx = db.begin_transaction().await?;
    let mut request = lock_request(&mut tx, id)
        .await?
        .ok_or(ExchangeError::InvalidParameter {
            message: "withdrawal not found".to_string(),
        })?;
    non_system_staff(&mut tx, actor_a, request.account_id).await?;
    non_system_staff(&mut tx, actor_b, request.account_id).await?;
    if request.status != "dead" {
        return Err(ExchangeError::InvalidParameter {
            message: "only a dead withdrawal can be rebroadcast".to_string(),
        });
    }
    let hashes: Vec<String> = sqlx::query_scalar(
        "SELECT tx_hash FROM withdrawal_attempts WHERE withdrawal_id = $1 AND tx_hash IS NOT NULL",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let spends = chain::spends(&mut *tx, crate::venue::id(), &request.token_ticker).await?;
    if spends
        .iter()
        .any(|spend| spend.live && hashes.contains(&spend.tx_hash))
    {
        return Err(ExchangeError::PreviousAttemptLive);
    }
    sqlx::query("INSERT INTO audit_log (actor_account_id, action, detail) VALUES (NULL, 'withdrawal_rebroadcast', $1)")
        .bind(serde_json::json!({ "withdrawal_id": id, "staff_a": actor_a, "staff_b": actor_b, "status": "approved" }))
        .execute(&mut *tx)
        .await?;
    set_status(&mut tx, &mut request, "approved", None).await?;
    tx.commit().await?;
    Ok(request)
}

/// `address_screen`: insert-only screening of a destination address.
pub async fn screen_address(
    db: &Db,
    actor: Uuid,
    token: &str,
    address: &str,
    list_name: &str,
    list_version: &str,
    outcome: &str,
) -> Result<Uuid> {
    Ok(sqlx::query_scalar(
        "INSERT INTO address_screenings (venue_id, token_ticker, address, list_name, list_version, outcome, decided_by)
         VALUES ($1, $2, $3, $4, $5, $6::screening_outcome, $7) RETURNING id",
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(address)
    .bind(list_name)
    .bind(list_version)
    .bind(outcome)
    .bind(actor)
    .fetch_one(&db.postgres)
    .await
    .map_err(ExchangeError::from_raised)?)
}
