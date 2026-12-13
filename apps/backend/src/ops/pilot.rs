//! Pilot gates, house book, daily close, filings, and pool sweeps (spec E).

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, Utc};
use sha2::{Digest, Sha256};
use sqlx::Row;
use uuid::Uuid;

use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::kyc;
use crate::venue;

use super::raised;

const PROCEDURE_SENTENCE: &str = "Vốn nhà cái vào bằng sao kê tài khoản mục đích house hoặc bằng nạp vào địa chỉ lưu ký book = house. Không có bút toán từ client_available sang house.";

pub fn accept_fixture() -> bool {
    cfg!(feature = "test-tools")
}

fn procedure_ready() -> bool {
    let Ok(body) = super::read_procedure("house") else {
        return false;
    };
    String::from_utf8_lossy(&body).contains(PROCEDURE_SENTENCE)
}

pub async fn missing_codes(db: &Db) -> Result<Vec<String>> {
    let rows: Vec<String> = sqlx::query_scalar("SELECT unnest(pilot_missing($1, $2))")
        .bind(venue::id())
        .bind(accept_fixture())
        .fetch_all(&db.postgres)
        .await
        .map_err(raised)?;
    let mut missing = rows;
    if !procedure_ready() {
        missing.push("procedure".into());
    } else if let Err(_) = super::procedures_check(db).await {
        missing.push("procedure".into());
    } else {
        let issued: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT body_sha256 FROM procedure_versions
             WHERE venue_id = $1 AND code = 'house' AND status = 'issued'
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind(venue::id())
        .fetch_optional(&db.postgres)
        .await?;
        let file = super::sha256(&super::read_procedure("house")?);
        if issued.as_deref() != Some(file.as_slice()) {
            missing.push("procedure".into());
        }
    }
    missing.sort();
    missing.dedup();
    Ok(missing)
}

pub async fn authorization_record(
    db: &Db,
    actor_a: Uuid,
    actor_b: Uuid,
    license_ref: &str,
    license_granted_on: NaiveDate,
    assessment_ref: &str,
    pentest_ref: &str,
    log_sink_ref: &str,
    network_ref: &str,
    cold_key_ref: &str,
    bank_attestation_ref: &str,
    test_fixture: bool,
) -> Result<Uuid> {
    if test_fixture && !accept_fixture() {
        return Err(ExchangeError::InvalidParameter {
            message: "fixture authorization is test-only".into(),
        });
    }
    let id: Uuid = sqlx::query_scalar(
        "SELECT authorization_record($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(venue::id())
    .bind(actor_a)
    .bind(actor_b)
    .bind(license_ref)
    .bind(license_granted_on)
    .bind(assessment_ref)
    .bind(pentest_ref)
    .bind(log_sink_ref)
    .bind(network_ref)
    .bind(cold_key_ref)
    .bind(bank_attestation_ref)
    .bind(test_fixture)
    .fetch_one(&db.postgres)
    .await
    .map_err(raised)?;
    Ok(id)
}

pub async fn drill_record(
    db: &Db,
    kind: &str,
    outcome: &str,
    rpo_seconds: Option<i32>,
    read_door_seconds: Option<i32>,
    retired_address: Option<&str>,
    replacement_address: Option<&str>,
    test_fixture: bool,
    actor_a: Uuid,
    actor_b: Uuid,
) -> Result<Uuid> {
    if test_fixture && !accept_fixture() {
        return Err(ExchangeError::InvalidParameter {
            message: "fixture drill is test-only".into(),
        });
    }
    let id: Uuid =
        sqlx::query_scalar("SELECT drill_record($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
            .bind(venue::id())
            .bind(kind)
            .bind(outcome)
            .bind(rpo_seconds)
            .bind(read_door_seconds)
            .bind(retired_address)
            .bind(replacement_address)
            .bind(test_fixture)
            .bind(actor_a)
            .bind(actor_b)
            .fetch_one(&db.postgres)
            .await
            .map_err(raised)?;
    Ok(id)
}

pub async fn pilot_arm(db: &Db, actor_a: Uuid, actor_b: Uuid) -> Result<serde_json::Value> {
    let regime: String = sqlx::query_scalar("SELECT regime::text FROM venues WHERE id = $1")
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
    if regime == "licensed_foreign" {
        return Err(ExchangeError::RegimeGate);
    }
    let procedure_ok = procedure_ready() && super::procedures_check(db).await.is_ok() && {
        let issued: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT body_sha256 FROM procedure_versions
             WHERE venue_id = $1 AND code = 'house' AND status = 'issued'
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind(venue::id())
        .fetch_optional(&db.postgres)
        .await?;
        let file = super::sha256(&super::read_procedure("house").unwrap_or_default());
        issued.as_deref() == Some(file.as_slice())
    };
    let value: serde_json::Value = sqlx::query_scalar("SELECT pilot_arm($1, $2, $3, $4, $5)")
        .bind(venue::id())
        .bind(actor_a)
        .bind(actor_b)
        .bind(accept_fixture())
        .bind(procedure_ok)
        .fetch_one(&db.postgres)
        .await
        .map_err(raised)?;
    Ok(value)
}

pub async fn house_open(
    db: &Db,
    actor_a: Uuid,
    actor_b: Uuid,
    signing_address: &str,
    legal_name: &str,
    registration_number: &str,
    bank_account: Option<&str>,
) -> Result<serde_json::Value> {
    let open: bool =
        sqlx::query_scalar("SELECT pilot_open FROM venue_controls WHERE venue_id = $1")
            .bind(venue::id())
            .fetch_one(&db.postgres)
            .await?;
    if !open {
        return Err(ExchangeError::PilotClosed);
    }
    let legal = crate::ops::role_names(db, actor_a).await?;
    let market = crate::ops::role_names(db, actor_b).await?;
    let a_ok = (legal.iter().any(|role| role == "legal")
        && market.iter().any(|role| role == "market"))
        || (legal.iter().any(|role| role == "market") && market.iter().any(|role| role == "legal"));
    if actor_a == actor_b {
        return Err(ExchangeError::SelfApproval);
    }
    if !a_ok {
        return Err(ExchangeError::RoleForbidden);
    }
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM accounts WHERE venue_id = $1 AND kind = 'house')",
    )
    .bind(venue::id())
    .fetch_one(&db.postgres)
    .await?;
    if exists {
        return Err(ExchangeError::HouseExists);
    }
    let address = signing_address.trim().to_ascii_lowercase();
    let account_id = crate::db::account_id_for(&address);
    let keys = kyc::keys()?;
    let id_hmac = keys.hmac_organization(registration_number);
    let taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM parties WHERE venue_id = $1 AND id_hmac = $2)",
    )
    .bind(venue::id())
    .bind(&id_hmac)
    .fetch_one(&db.postgres)
    .await?;
    if taken {
        return Err(ExchangeError::DuplicateIdentity);
    }
    let regime: String = sqlx::query_scalar("SELECT regime::text FROM venues WHERE id = $1")
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
    let (party_kind, investor_class) = if regime == "licensed_foreign" {
        ("foreign_organization", "foreign")
    } else {
        ("vn_organization", "domestic")
    };
    let mut tx = db.begin_transaction().await?;
    sqlx::query(
        "INSERT INTO accounts (id, venue_id, signing_address, status, kind, investor_class)
         VALUES ($1, $2, $3, 'approved', 'house', $4::investor_class)",
    )
    .bind(account_id)
    .bind(venue::id())
    .bind(&address)
    .bind(investor_class)
    .execute(&mut *tx)
    .await
    .map_err(raised)?;
    let party_id: Uuid = sqlx::query_scalar(
        "INSERT INTO parties (venue_id, account_id, kind, id_hmac)
         VALUES ($1, $2, $3::party_kind, $4) RETURNING id",
    )
    .bind(venue::id())
    .bind(account_id)
    .bind(party_kind)
    .bind(&id_hmac)
    .fetch_one(&mut *tx)
    .await
    .map_err(raised)?;
    sqlx::query("UPDATE accounts SET party_id = $2 WHERE id = $1")
        .bind(account_id)
        .bind(party_id)
        .execute(&mut *tx)
        .await?;
    let application_id: Uuid = sqlx::query_scalar(
        "INSERT INTO kyc_applications (account_id, party_id, decision, decided_by, decided_at, channel)
         VALUES ($1, $2, 'approved', $3, CURRENT_TIMESTAMP, 'internal') RETURNING id",
    )
    .bind(account_id)
    .bind(party_id)
    .bind(actor_a)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO screening_results (application_id, list_name, list_version, outcome, decided_by)
         VALUES ($1, 'house-internal', 'internal', 'clear', $2)",
    )
    .bind(application_id)
    .bind(actor_a)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO account_match_keys (account_id, owner_hmac) VALUES ($1, $2)")
        .bind(account_id)
        .bind(&id_hmac)
        .execute(&mut *tx)
        .await?;
    let sealed = keys.seal(legal_name.as_bytes())?;
    sqlx::query(
        "INSERT INTO party_attributes (party_id, application_id, field, ciphertext)
         VALUES ($1, $2, 'legal_name', $3)",
    )
    .bind(party_id)
    .bind(application_id)
    .bind(&sealed)
    .execute(&mut *tx)
    .await?;
    let reference =
        format!("HOUSE-{}", &account_id.simple().to_string()[..12]).to_ascii_uppercase();
    let bank_hmac = bank_account.map(|raw| crate::fiat::account_hmac(&keys, raw));
    sqlx::query(
        "INSERT INTO house_deposit_refs (venue_id, account_id, reference, bank_hmac)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(venue::id())
    .bind(account_id)
    .bind(&reference)
    .bind(&bank_hmac)
    .execute(&mut *tx)
    .await?;
    sqlx::query("SELECT house_enable_flag($1)")
        .bind(venue::id())
        .execute(&mut *tx)
        .await
        .map_err(raised)?;
    sqlx::query(
        "INSERT INTO audit_log (actor_staff_id, action, detail) VALUES ($1, 'house_opened', $2)",
    )
    .bind(actor_a)
    .bind(serde_json::json!({ "account_id": account_id }))
    .execute(&mut *tx)
    .await
    .map_err(raised)?;
    if regime == "licensed_foreign" {
        sqlx::query(
            "INSERT INTO liquidity_permits (venue_id, mode, license_clause_ref, effective_at, actor_a, actor_b)
             VALUES ($1, 'house_only', 'house-open', CURRENT_TIMESTAMP, $2, $3)",
        )
        .bind(venue::id())
        .bind(actor_a)
        .bind(actor_b)
        .execute(&mut *tx)
        .await
        .map_err(raised)?;
    }
    tx.commit().await.map_err(raised)?;
    Ok(serde_json::json!({
        "account_id": account_id,
        "reference": reference,
    }))
}

pub async fn house_account(db: &Db) -> Result<Option<Uuid>> {
    let id = sqlx::query_scalar("SELECT id FROM accounts WHERE venue_id = $1 AND kind = 'house'")
        .bind(venue::id())
        .fetch_optional(&db.postgres)
        .await?;
    Ok(id)
}

pub async fn pool_owed(db: &Db, token: &str) -> Result<i128> {
    let value: Option<String> = sqlx::query_scalar(
        "SELECT owed_to_house::text FROM pool_positions WHERE venue_id = $1 AND token_ticker = $2",
    )
    .bind(venue::id())
    .bind(token)
    .fetch_optional(&db.postgres)
    .await?;
    Ok(value.and_then(|text| text.parse().ok()).unwrap_or(0))
}

pub async fn add_pool(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    token: &str,
    delta: i128,
) -> Result<()> {
    if delta == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO pool_positions (venue_id, token_ticker, owed_to_house, updated_at)
         VALUES ($1, $2, $3::numeric, CURRENT_TIMESTAMP)
         ON CONFLICT (venue_id, token_ticker) DO UPDATE
         SET owed_to_house = pool_positions.owed_to_house + EXCLUDED.owed_to_house,
             updated_at = CURRENT_TIMESTAMP",
    )
    .bind(venue::id())
    .bind(token)
    .bind(delta.to_string())
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Spec E 9.1 deltas for one house slice.
pub fn slice_deltas(
    quote_credit_house: i128,
    quote_debit_house: i128,
    base_credit_house: i128,
    base_debit_house: i128,
    buyer_is_house: bool,
    seller_is_house: bool,
    seller_fee: u128,
    tax: u128,
    buyer_fee: u128,
) -> (i128, i128) {
    let quote = quote_credit_house - quote_debit_house
        + if buyer_is_house {
            (seller_fee + tax) as i128
        } else {
            0
        };
    let base = base_credit_house - base_debit_house
        + if seller_is_house {
            buyer_fee as i128
        } else {
            0
        };
    (quote, base)
}

pub async fn record_trade_pool(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    quote: &str,
    base: &str,
    trade: &crate::models::domain::Trade,
) -> Result<()> {
    let buyer_house: bool = sqlx::query_scalar("SELECT kind = 'house' FROM accounts WHERE id = $1")
        .bind(trade.buyer_account_id)
        .fetch_one(&mut **tx)
        .await?;
    let seller_house: bool =
        sqlx::query_scalar("SELECT kind = 'house' FROM accounts WHERE id = $1")
            .bind(trade.seller_account_id)
            .fetch_one(&mut **tx)
            .await?;
    if buyer_house == seller_house {
        return Ok(());
    }
    let pay = trade.quote_amount as i128;
    let seller_fee = trade.seller_fee as i128;
    let tax = trade.tax_amount as i128;
    let quote_delta = if buyer_house {
        -pay + seller_fee + tax
    } else {
        pay - seller_fee - trade.seller_vat as i128 - tax
    };
    let base_delta = if buyer_house {
        trade.size as i128 - trade.buyer_fee as i128 - trade.buyer_vat as i128
    } else {
        -(trade.size as i128) + trade.buyer_fee as i128
    };
    add_pool(tx, quote, quote_delta).await?;
    add_pool(tx, base, base_delta).await?;
    Ok(())
}

pub async fn filing_overdue(db: &Db, as_of: DateTime<Utc>) -> Result<bool> {
    let offset = FixedOffset::east_opt(7 * 3600).expect("offset");
    let local = as_of.with_timezone(&offset);
    if local.day() < 11 {
        return Ok(false);
    }
    let prev = if local.month() == 1 {
        NaiveDate::from_ymd_opt(local.year() - 1, 12, 1)
    } else {
        NaiveDate::from_ymd_opt(local.year(), local.month() - 1, 1)
    }
    .expect("month");
    let opened: Option<DateTime<Utc>> =
        sqlx::query_scalar("SELECT pilot_opened_at FROM venue_controls WHERE venue_id = $1")
            .bind(venue::id())
            .fetch_one(&db.postgres)
            .await?;
    let Some(opened) = opened else {
        return Ok(false);
    };
    let opened_local = opened.with_timezone(&offset);
    let opened_month =
        NaiveDate::from_ymd_opt(opened_local.year(), opened_local.month(), 1).expect("month");
    if opened_month > prev {
        return Ok(false);
    }
    let month = format!("{:04}-{:02}", prev.year(), prev.month());
    let on_time: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM regulatory_filings
            WHERE venue_id = $1 AND month = $2 AND on_time
         )",
    )
    .bind(venue::id())
    .bind(&month)
    .fetch_one(&db.postgres)
    .await?;
    Ok(!on_time)
}

pub async fn note_filing_overdue(db: &Db) -> Result<()> {
    if !filing_overdue(db, Utc::now()).await? {
        return Ok(());
    }
    let open: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM incidents
            WHERE venue_id = $1 AND reason = 'filing_overdue' AND level = 'S3'
         )",
    )
    .bind(venue::id())
    .fetch_one(&db.postgres)
    .await?;
    if open {
        return Ok(());
    }
    let system: Uuid =
        sqlx::query_scalar("SELECT id FROM staff_members WHERE venue_id = $1 AND is_system")
            .bind(venue::id())
            .fetch_one(&db.postgres)
            .await?;
    sqlx::query(
        "INSERT INTO incidents (venue_id, level, customer_impact, reason, actor_a, drill)
         VALUES ($1, 'S3', FALSE, 'filing_overdue', $2, FALSE)",
    )
    .bind(venue::id())
    .bind(system)
    .execute(&db.postgres)
    .await?;
    Ok(())
}

async fn latest_recon_clean(db: &Db, token: &str, book: &str) -> Result<bool> {
    let clean: Option<bool> = sqlx::query_scalar(
        "SELECT clean FROM reconciliations
         WHERE venue_id = $1 AND token_ticker = $2 AND book = $3::custody_book
         ORDER BY id DESC LIMIT 1",
    )
    .bind(venue::id())
    .bind(token)
    .bind(book)
    .fetch_optional(&db.postgres)
    .await?;
    Ok(clean.unwrap_or(false))
}

pub async fn asset_go_live(db: &Db, market_id: &str, actor_a: Uuid, actor_b: Uuid) -> Result<()> {
    if actor_a == actor_b {
        return Err(ExchangeError::SelfApproval);
    }
    let controls = sqlx::query(
        "SELECT pilot_open, house_enabled FROM venue_controls WHERE venue_id = $1 FOR UPDATE",
    )
    .bind(venue::id())
    .fetch_one(&db.postgres)
    .await?;
    if !controls.get::<bool, _>("pilot_open") {
        return Err(ExchangeError::PilotClosed);
    }
    if !controls.get::<bool, _>("house_enabled") {
        return Err(ExchangeError::HouseClosed);
    }
    let market = db.get_market(market_id).await?;
    let regime: String = sqlx::query_scalar("SELECT regime::text FROM venues WHERE id = $1")
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
    let profile_quote: Option<String> =
        sqlx::query_scalar("SELECT quote_ticker FROM venues WHERE id = $1")
            .bind(venue::id())
            .fetch_one(&db.postgres)
            .await?;
    let foreign = regime == "licensed_foreign";
    if market.venue_id != venue::id() {
        return Err(if foreign {
            ExchangeError::QuoteNotProfile
        } else {
            ExchangeError::QuoteNotVnd
        });
    }
    if foreign {
        if market.quote_ticker != profile_quote.clone().unwrap_or_default() {
            return Err(ExchangeError::QuoteNotProfile);
        }
    } else if market.quote_ticker != "VND" {
        return Err(ExchangeError::QuoteNotVnd);
    }
    if market.status == crate::models::domain::MarketStatus::Delisted {
        return Err(ExchangeError::InvalidParameter {
            message: "delisted".into(),
        });
    }
    if !foreign && filing_overdue(db, Utc::now()).await? {
        return Err(ExchangeError::FilingOverdue);
    }
    let mut missing = Vec::new();
    let policy = sqlx::query(
        "SELECT confirmations_credit, confirmations_final, network::text AS network,
                hot_per_tx::text AS hot_per_tx, hot_daily::text AS hot_daily,
                warm_per_tx::text AS warm_per_tx, warm_daily::text AS warm_daily,
                account_per_tx::text AS account_per_tx, account_daily::text AS account_daily,
                recon_tolerance_atoms::text AS recon
         FROM asset_policies
         WHERE venue_id = $1 AND token_ticker = $2 AND effective_at <= CURRENT_TIMESTAMP
         ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .bind(&market.base_ticker)
    .fetch_optional(&db.postgres)
    .await?;
    let Some(policy) = policy else {
        return Err(ExchangeError::AssetNotReady {
            message: "confirmations,limits,price_band,recon,surveillance,proving".into(),
        });
    };
    let network: String = policy.get("network");
    let credit: i32 = policy.get("confirmations_credit");
    let final_n: i32 = policy.get("confirmations_final");
    let floor = match network.as_str() {
        "bitcoin" => 6,
        "evm" => 64,
        "sim" if accept_fixture() => 0,
        "sim" => return Err(ExchangeError::SimAsset),
        _ => return Err(ExchangeError::NetworkUnknown),
    };
    if final_n < credit || final_n < floor {
        missing.push("confirmations");
    }
    let positive = |column: &str| policy.get::<String, _>(column).parse::<u128>().unwrap_or(0) > 0;
    let warm: u128 = policy.get::<String, _>("warm_per_tx").parse().unwrap_or(0);
    let hot: u128 = policy.get::<String, _>("hot_per_tx").parse().unwrap_or(0);
    if !(positive("hot_per_tx")
        && positive("hot_daily")
        && positive("warm_per_tx")
        && positive("warm_daily")
        && positive("account_per_tx")
        && positive("account_daily")
        && warm >= hot)
    {
        missing.push("limits");
    }
    let band: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM circuit_breakers
            WHERE market_id = $1 AND effective_at <= CURRENT_TIMESTAMP
         ) AND EXISTS (
            SELECT 1 FROM market_risk
            WHERE market_id = $1 AND effective_at <= CURRENT_TIMESTAMP
         )",
    )
    .bind(market_id)
    .fetch_one(&db.postgres)
    .await?;
    if !band {
        missing.push("price_band");
    }
    if policy.get::<String, _>("recon").parse::<u128>().is_err() {
        missing.push("recon");
    }
    let surveillance: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM surveillance_parameters
            WHERE venue_id = $1 AND effective_at <= CURRENT_TIMESTAMP AND house_share_bps IS NOT NULL
         )",
    )
    .bind(venue::id())
    .fetch_one(&db.postgres)
    .await?;
    if !surveillance {
        missing.push("surveillance");
    }
    let proving = if market.base_ticker == "VND" {
        false
    } else {
        let credit_at: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT MIN(created_at) FROM ledger_entries
             WHERE venue_id = $1 AND token_ticker = $2 AND business_code = 'treasury_credit' AND credit > 0",
        )
        .bind(venue::id())
        .bind(&market.base_ticker)
        .fetch_one(&db.postgres)
        .await?;
        match credit_at {
            Some(at) => {
                let newer: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                        SELECT 1 FROM reconciliations
                        WHERE venue_id = $1 AND token_ticker = $2 AND book = 'client'
                          AND clean AND at > $3
                     )",
                )
                .bind(venue::id())
                .bind(&market.base_ticker)
                .bind(at)
                .fetch_one(&db.postgres)
                .await?;
                newer
            }
            None => false,
        }
    };
    let vnd_proving = if foreign {
        true
    } else {
        let client_lines: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM bank_statement_lines l
             JOIN venue_bank_accounts a ON a.id = l.venue_bank_account_id
             WHERE a.venue_id = $1 AND a.purpose = 'client' AND l.amount >= 1 AND l.status <> 'rejected'",
        )
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
        let house_lines: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM bank_statement_lines l
             JOIN venue_bank_accounts a ON a.id = l.venue_bank_account_id
             WHERE a.venue_id = $1 AND a.purpose = 'house' AND l.amount >= 1 AND l.status <> 'rejected'",
        )
        .bind(venue::id())
        .fetch_one(&db.postgres)
        .await?;
        client_lines > 0 && house_lines > 0 && latest_recon_clean(db, "VND", "client").await?
    };
    if !proving || !vnd_proving {
        missing.push("proving");
    }
    if !missing.is_empty() {
        return Err(ExchangeError::AssetNotReady {
            message: missing.join(","),
        });
    }
    let previous: Option<String> = sqlx::query_scalar(
        "SELECT m.base_ticker
         FROM go_live_events g
         JOIN markets m ON m.id = g.market_id
         WHERE g.venue_id = $1 AND m.base_ticker <> $2
         ORDER BY g.created_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .bind(&market.base_ticker)
    .fetch_optional(&db.postgres)
    .await?;
    if let Some(token) = previous {
        let event_at: DateTime<Utc> = sqlx::query_scalar(
            "SELECT g.created_at FROM go_live_events g
             JOIN markets m ON m.id = g.market_id
             WHERE g.venue_id = $1 AND m.base_ticker = $2
             ORDER BY g.created_at DESC LIMIT 1",
        )
        .bind(venue::id())
        .bind(&token)
        .fetch_one(&db.postgres)
        .await?;
        let clean: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM reconciliations
                WHERE venue_id = $1 AND token_ticker = $2 AND clean AND at > $3
             )",
        )
        .bind(venue::id())
        .bind(&token)
        .bind(event_at)
        .fetch_one(&db.postgres)
        .await?;
        if !clean {
            return Err(ExchangeError::PreviousAssetOpen);
        }
    }
    if !foreign {
        let listed: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM listing_notices WHERE market_id = $1)
            AND (
                SELECT COUNT(DISTINCT f.agency)
                FROM listing_filings f
                JOIN listing_notices n ON n.id = f.notice_id
                WHERE n.market_id = $1 AND f.agency IN ('mof', 'mps', 'sbv')
            ) >= 3
            AND EXISTS (
                SELECT 1 FROM disclosures d
                JOIN listing_notices n ON n.id = d.listing_notice_id
                WHERE n.market_id = $1 AND d.kind = 'listing' AND d.published_at IS NOT NULL
            )",
        )
        .bind(market_id)
        .fetch_one(&db.postgres)
        .await?;
        if !listed {
            return Err(ExchangeError::ListingIncomplete);
        }
    }
    let mut tx = db.begin_transaction().await?;
    sqlx::query(
        "INSERT INTO go_live_events (venue_id, market_id, actor_a, actor_b) VALUES ($1, $2, $3, $4)",
    )
    .bind(venue::id())
    .bind(market_id)
    .bind(actor_a)
    .bind(actor_b)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE markets SET status = 'trading' WHERE id = $1")
        .bind(market_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO market_status_events (market_id, status, reason, actor_a, actor_b)
         VALUES ($1, 'trading', 'asset_go_live', $2, $3)",
    )
    .bind(market_id)
    .bind(actor_a)
    .bind(actor_b)
    .execute(&mut *tx)
    .await?;
    let quote_credit = if foreign {
        profile_quote.clone().unwrap_or_else(|| "VND".to_string())
    } else {
        "VND".to_string()
    };
    for token in [market.base_ticker.as_str(), quote_credit.as_str()] {
        sqlx::query(
            "UPDATE asset_controls SET credits_enabled = TRUE WHERE venue_id = $1 AND token_ticker = $2",
        )
        .bind(venue::id())
        .bind(token)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn pool_sweep(
    db: &Db,
    token: &str,
    amount: u128,
    direction: &str,
    actor_a: Uuid,
    actor_b: Uuid,
) -> Result<Uuid> {
    if actor_a == actor_b || amount == 0 || !matches!(direction, "to_house" | "to_client") {
        return Err(ExchangeError::InvalidParameter {
            message: "pool sweep".into(),
        });
    }
    let owed = pool_owed(db, token).await?;
    let inflight: i128 = sqlx::query_scalar::<_, String>(
        "SELECT COALESCE(SUM(amount), 0)::text FROM pool_transfers
         WHERE venue_id = $1 AND token_ticker = $2 AND status IN ('awaiting_bank', 'in_flight')",
    )
    .bind(venue::id())
    .bind(token)
    .fetch_one(&db.postgres)
    .await?
    .parse()
    .unwrap_or(0);
    let available = if direction == "to_house" {
        owed - inflight
    } else {
        -owed - inflight
    };
    if available < amount as i128 {
        return Err(ExchangeError::PoolExceeds);
    }
    let status = if token == "VND" {
        "awaiting_bank"
    } else {
        "in_flight"
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO pool_transfers (venue_id, token_ticker, amount, direction, status, reference, actor_a, actor_b)
         VALUES ($1, $2, $3::numeric, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(venue::id())
    .bind(token)
    .bind(amount.to_string())
    .bind(direction)
    .bind(status)
    .bind(format!("pool-{}", Uuid::new_v4()))
    .bind(actor_a)
    .bind(actor_b)
    .fetch_one(&db.postgres)
    .await?;
    Ok(id)
}

pub async fn settle_pool(db: &Db) -> Result<()> {
    let rows = sqlx::query(
        "SELECT id, token_ticker, amount::text AS amount, direction, status, reference, tx_id
         FROM pool_transfers WHERE venue_id = $1 AND status <> 'posted'",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    for row in rows {
        let id: Uuid = row.get("id");
        let token: String = row.get("token_ticker");
        let amount: u128 = row.get::<String, _>("amount").parse().unwrap_or(0);
        let direction: String = row.get("direction");
        let reference: String = row.get("reference");
        if token != "VND" {
            continue;
        }
        let lines = sqlx::query(
            "SELECT l.amount::text AS amount, a.purpose::text AS purpose
             FROM bank_statement_lines l
             JOIN venue_bank_accounts a ON a.id = l.venue_bank_account_id
             WHERE a.venue_id = $1 AND position($2 in l.narrative) > 0",
        )
        .bind(venue::id())
        .bind(&reference)
        .fetch_all(&db.postgres)
        .await?;
        let mut client = 0i128;
        let mut house = 0i128;
        for line in lines {
            let value: i128 = line.get::<String, _>("amount").parse().unwrap_or(0);
            let purpose: String = line.get("purpose");
            if purpose == "client" {
                client = value;
            }
            if purpose == "house" {
                house = value;
            }
        }
        let ready = if direction == "to_house" {
            client == -(amount as i128) && house == amount as i128
        } else {
            house == -(amount as i128) && client == amount as i128
        };
        if !ready {
            continue;
        }
        let tx_id = Uuid::new_v4();
        let mut tx = db.begin_transaction().await?;
        let (debit, credit) = if direction == "to_house" {
            (LedgerAccount::BankHouse, LedgerAccount::BankClient)
        } else {
            (LedgerAccount::BankClient, LedgerAccount::BankHouse)
        };
        db.post_ledger(
            &mut tx,
            tx_id,
            Uuid::new_v4(),
            "house_settle",
            &[
                LedgerLine::debit(debit, None, "VND", amount),
                LedgerLine::credit(credit, None, "VND", amount),
            ],
        )
        .await?;
        let delta = if direction == "to_house" {
            -(amount as i128)
        } else {
            amount as i128
        };
        add_pool(&mut tx, "VND", delta).await?;
        sqlx::query("UPDATE pool_transfers SET status = 'posted', tx_id = $2 WHERE id = $1")
            .bind(id)
            .bind(tx_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}

pub async fn daily_close(db: &Db, book_date: NaiveDate) -> Result<Vec<serde_json::Value>> {
    crate::fiat::reconcile(db).await?;
    let house: bool =
        sqlx::query_scalar("SELECT house_enabled FROM venue_controls WHERE venue_id = $1")
            .bind(venue::id())
            .fetch_one(&db.postgres)
            .await?;
    let mut tokens: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT token_ticker FROM asset_policies WHERE venue_id = $1
         UNION SELECT 'VND'",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    tokens.sort();
    tokens.dedup();
    let books: &[&str] = if house {
        &["client", "house"]
    } else {
        &["client"]
    };
    let mut out = Vec::new();
    for token in tokens {
        for book in books {
            let recon = sqlx::query(
                "SELECT clean, reason, claim_gap::text AS claim_gap
                 FROM reconciliations
                 WHERE venue_id = $1 AND token_ticker = $2 AND book = $3::custody_book
                 ORDER BY id DESC LIMIT 1",
            )
            .bind(venue::id())
            .bind(&token)
            .bind(*book)
            .fetch_optional(&db.postgres)
            .await?;
            let owed = pool_owed(db, &token).await?;
            let formula = pool_formula(db, &token).await?;
            let mut clean = recon
                .as_ref()
                .map(|row| row.get::<bool, _>("clean"))
                .unwrap_or(false);
            let mut reason = recon
                .as_ref()
                .and_then(|row| row.get::<Option<String>, _>("reason"));
            if owed != formula {
                clean = false;
                reason = Some("pool_mismatch".into());
            }
            let payload = serde_json::json!({
                "token": token,
                "book": book,
                "clean": clean,
                "pool_owed": owed.to_string(),
                "reason": reason,
            });
            let hash = Sha256::digest(payload.to_string().as_bytes()).to_vec();
            let previous: Option<(bool, Option<String>)> = sqlx::query_as(
                "SELECT clean, reason FROM daily_closes
                 WHERE venue_id = $1 AND book_date = $2 AND token_ticker = $3 AND book = $4::custody_book
                 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(venue::id())
            .bind(book_date)
            .bind(&token)
            .bind(*book)
            .fetch_optional(&db.postgres)
            .await?;
            let changed = previous
                .as_ref()
                .map(|(was, why)| *was != clean || why != &reason)
                .unwrap_or(true);
            if changed {
                sqlx::query(
                    "INSERT INTO daily_closes (venue_id, book_date, token_ticker, book, clean, reason, content_sha256)
                     VALUES ($1, $2, $3, $4::custody_book, $5, $6, $7)",
                )
                .bind(venue::id())
                .bind(book_date)
                .bind(&token)
                .bind(*book)
                .bind(clean)
                .bind(&reason)
                .bind(&hash)
                .execute(&db.postgres)
                .await?;
            }
            out.push(payload);
        }
    }
    let all_clean = out.iter().all(|row| row["clean"] == true);
    crate::metrics::set_daily_close(all_clean);
    Ok(out)
}

async fn pool_formula(db: &Db, token: &str) -> Result<i128> {
    let fills: Vec<(Uuid, Uuid, Uuid, String, String, String)> = sqlx::query_as(
        "SELECT t.id, t.buyer_account_id, t.seller_account_id,
                t.seller_fee::text, t.tax_amount::text, t.buyer_fee::text
         FROM trades t
         JOIN markets m ON m.id = t.market_id
         WHERE m.venue_id = $1 AND (m.quote_ticker = $2 OR m.base_ticker = $2)",
    )
    .bind(venue::id())
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    let mut total = 0i128;
    for (trade_id, buyer, seller, seller_fee, tax, buyer_fee) in fills {
        let buyer_house: bool =
            sqlx::query_scalar("SELECT kind = 'house' FROM accounts WHERE id = $1")
                .bind(buyer)
                .fetch_one(&db.postgres)
                .await?;
        let seller_house: bool =
            sqlx::query_scalar("SELECT kind = 'house' FROM accounts WHERE id = $1")
                .bind(seller)
                .fetch_one(&db.postgres)
                .await?;
        if buyer_house == seller_house {
            continue;
        }
        let tx_id: Option<Uuid> =
            sqlx::query_scalar("SELECT tx_id FROM ledger_entries WHERE trade_id = $1 LIMIT 1")
                .bind(trade_id)
                .fetch_optional(&db.postgres)
                .await?;
        let Some(tx_id) = tx_id else { continue };
        let gross = sqlx::query(
            "SELECT
                COALESCE(SUM(credit) FILTER (WHERE token_ticker = $2 AND account IN ('house', 'house_locked')), 0)::text AS c,
                COALESCE(SUM(debit) FILTER (WHERE token_ticker = $2 AND account IN ('house', 'house_locked')), 0)::text AS d
             FROM ledger_entries WHERE tx_id = $1",
        )
        .bind(tx_id)
        .bind(token)
        .fetch_one(&db.postgres)
        .await?;
        let credit: i128 = gross.get::<String, _>("c").parse().unwrap_or(0);
        let debit: i128 = gross.get::<String, _>("d").parse().unwrap_or(0);
        let quote_ticker: String = sqlx::query_scalar(
            "SELECT m.quote_ticker FROM trades t JOIN markets m ON m.id = t.market_id WHERE t.id = $1",
        )
        .bind(trade_id)
        .fetch_one(&db.postgres)
        .await?;
        if token == quote_ticker {
            let (quote, _) = slice_deltas(
                credit,
                debit,
                0,
                0,
                buyer_house,
                seller_house,
                seller_fee.parse().unwrap_or(0),
                tax.parse().unwrap_or(0),
                buyer_fee.parse().unwrap_or(0),
            );
            total += quote;
        } else {
            let (_, base) = slice_deltas(
                0,
                0,
                credit,
                debit,
                buyer_house,
                seller_house,
                seller_fee.parse().unwrap_or(0),
                tax.parse().unwrap_or(0),
                buyer_fee.parse().unwrap_or(0),
            );
            total += base;
        }
    }
    let settled: i128 = sqlx::query_scalar::<_, String>(
        "SELECT COALESCE(SUM(CASE WHEN direction = 'to_house' THEN -amount ELSE amount END), 0)::text
         FROM pool_transfers WHERE venue_id = $1 AND token_ticker = $2 AND status = 'posted'",
    )
    .bind(venue::id())
    .bind(token)
    .fetch_one(&db.postgres)
    .await?
    .parse()
    .unwrap_or(0);
    Ok(total + settled)
}

pub async fn status(db: &Db) -> Result<serde_json::Value> {
    let row = sqlx::query(
        "SELECT pilot_open, house_enabled, house_trading_halted, pilot_opened_at
         FROM venue_controls WHERE venue_id = $1",
    )
    .bind(venue::id())
    .fetch_one(&db.postgres)
    .await?;
    let missing = missing_codes(db).await.unwrap_or_default();
    let pools = sqlx::query(
        "SELECT token_ticker, owed_to_house::text AS owed FROM pool_positions WHERE venue_id = $1 ORDER BY token_ticker",
    )
    .bind(venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let granted: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT license_granted_on FROM operating_authorizations
         WHERE venue_id = $1 AND ($2 OR NOT test_fixture)
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(venue::id())
    .bind(accept_fixture())
    .fetch_optional(&db.postgres)
    .await?;
    Ok(serde_json::json!({
        "venue_id": venue::id(),
        "pilot_open": row.get::<bool, _>("pilot_open"),
        "house_enabled": row.get::<bool, _>("house_enabled"),
        "house_trading_halted": row.get::<bool, _>("house_trading_halted"),
        "pilot_opened_at": row.get::<Option<DateTime<Utc>>, _>("pilot_opened_at"),
        "missing": missing,
        "license_granted_on": granted,
        "license_days": granted.map(|day| (Utc::now().date_naive() - day).num_days()),
        "pool_owed": pools.iter().map(|pool| serde_json::json!({
            "token": pool.get::<String, _>("token_ticker"),
            "owed": pool.get::<String, _>("owed"),
        })).collect::<Vec<_>>(),
    }))
}
