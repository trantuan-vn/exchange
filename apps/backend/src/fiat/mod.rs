//! VND gateway (spec C 5.3 and 10). Money moves only when a statement line is imported.
//! `fiatd` reads the staff-selected source: bank API, statement files, or Napas.
//! Tests push lines through [`sim_statement`].

use rand::Rng;
use sqlx::{Postgres, Row, Transaction};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::custody::{notify, policy};
use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::kyc::PiiKeys;
use crate::models::domain::{Account, AccountStatus, InvestorClass};

pub mod feed;
pub mod payout;
pub mod unmatched;

pub const VND: &str = "VND";
const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Digits of an account number, everything else dropped.
pub fn digits(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_digit).collect()
}

/// NFC, diacritics removed, ASCII upper case, whitespace collapsed.
pub fn normalize_name(raw: &str) -> String {
    let nfc: String = raw.nfc().collect();
    let stripped: String = nfc
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .map(|c| match c {
            'đ' | 'Đ' => 'D',
            other => other,
        })
        .collect();
    stripped
        .to_ascii_uppercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn valid_account_number(number: &str) -> bool {
    (6..=20).contains(&number.len())
}

pub fn account_hmac(keys: &PiiKeys, raw: &str) -> Vec<u8> {
    keys.hmac(&format!("bank_account:{}", digits(raw)))
}

pub fn name_hmac(keys: &PiiKeys, raw: &str) -> Vec<u8> {
    keys.hmac(&format!("bank_name:{}", normalize_name(raw)))
}

/// Fields of the latest approved application, opened.
async fn profile_field(
    db: &Db,
    keys: &PiiKeys,
    account_id: Uuid,
    fields: &[&str],
) -> Result<Option<String>> {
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
        "#,
    )
    .bind(account_id)
    .fetch_all(&db.postgres)
    .await?;
    for wanted in fields {
        for row in &rows {
            let field: String = row.try_get("field")?;
            if field == *wanted {
                let ciphertext: Vec<u8> = row.try_get("ciphertext")?;
                return Ok(Some(keys.open_string(&ciphertext)?));
            }
        }
    }
    Ok(None)
}

pub(crate) async fn profile_name(db: &Db, keys: &PiiKeys, account_id: Uuid) -> Result<String> {
    profile_field(db, keys, account_id, &["full_name", "legal_name"])
        .await?
        .ok_or(ExchangeError::KycIncomplete)
}

fn is_foreign(account: &Account) -> bool {
    account.investor_class == Some(InvestorClass::Foreign)
}

#[derive(Debug, Clone)]
pub struct ClientBankAccount {
    pub id: Uuid,
    pub account_id: Uuid,
    pub kind: String,
    pub account_hmac: Vec<u8>,
    pub name_hmac: Vec<u8>,
    pub bank_code: String,
    pub last4: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

fn last4_of(number: &str) -> String {
    number
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

fn bank_row(keys: &PiiKeys, row: &sqlx::postgres::PgRow) -> Result<ClientBankAccount> {
    let ciphertext: Vec<u8> = row.try_get("account_ciphertext")?;
    // A lost Transit key must not hide the rest of the account page. The HMAC
    // still identifies the row. `last4` stays empty until the owner re-links
    // and the insert reseals the number with the current key.
    let last4 = match keys.open_string(&ciphertext) {
        Ok(number) => last4_of(&number),
        Err(error) => {
            log::error!("bank account decrypt failed: {error}");
            String::new()
        }
    };
    Ok(ClientBankAccount {
        id: row.try_get("id")?,
        account_id: row.try_get("account_id")?,
        kind: row.try_get("kind")?,
        account_hmac: row.try_get("account_hmac")?,
        name_hmac: row.try_get("name_hmac")?,
        bank_code: row.try_get("bank_code")?,
        last4,
        created_at: row.try_get("created_at")?,
    })
}

pub async fn bank_accounts(
    db: &Db,
    keys: &PiiKeys,
    account_id: Uuid,
) -> Result<Vec<ClientBankAccount>> {
    let rows = sqlx::query(
        "SELECT id, account_id, kind, account_ciphertext, account_hmac, name_hmac, bank_code, created_at
         FROM client_bank_accounts WHERE venue_id = $1 AND account_id = $2 ORDER BY created_at",
    )
    .bind(crate::venue::id())
    .bind(account_id)
    .fetch_all(&db.postgres)
    .await?;
    rows.iter().map(|row| bank_row(keys, row)).collect()
}

/// A domestic approved customer links an account in their own name.
pub async fn link_bank_account(
    db: &Db,
    keys: &PiiKeys,
    account: &Account,
    account_number: &str,
    holder_name: &str,
    bank_code: &str,
) -> Result<ClientBankAccount> {
    if account.status != AccountStatus::Approved {
        return Err(ExchangeError::AccountNotApproved);
    }
    if is_foreign(account) {
        return Err(ExchangeError::DedicatedAccountInvalid);
    }
    let number = digits(account_number);
    if !valid_account_number(&number) {
        return Err(ExchangeError::InvalidParameter {
            message: "account number must have 6 to 20 digits".to_string(),
        });
    }
    let bank_code = bank_code.trim();
    if bank_code.is_empty() || bank_code.len() > 32 {
        return Err(ExchangeError::InvalidParameter {
            message: "bank_code is required".to_string(),
        });
    }
    let profile = profile_name(db, keys, account.id).await?;
    let holder_hmac = name_hmac(keys, holder_name);
    if holder_hmac != name_hmac(keys, &profile) {
        return Err(ExchangeError::BankNameMismatch);
    }
    let row = sqlx::query(
        r#"
        INSERT INTO client_bank_accounts (venue_id, account_id, kind, account_ciphertext, account_hmac, name_hmac, bank_code)
        VALUES ($1, $2, 'linked', $3, $4, $5, $6)
        ON CONFLICT (venue_id, account_hmac) DO UPDATE
        SET account_ciphertext = EXCLUDED.account_ciphertext,
            name_hmac = EXCLUDED.name_hmac,
            bank_code = EXCLUDED.bank_code
        WHERE client_bank_accounts.account_id = EXCLUDED.account_id
        RETURNING id, account_id, kind, account_ciphertext, account_hmac, name_hmac, bank_code, created_at
        "#,
    )
    .bind(crate::venue::id())
    .bind(account.id)
    .bind(keys.seal(number.as_bytes())?)
    .bind(account_hmac(keys, &number))
    .bind(&holder_hmac)
    .bind(bank_code)
    .fetch_optional(&db.postgres)
    .await?;
    match row {
        Some(row) => bank_row(keys, &row),
        None => bank_accounts(db, keys, account.id)
            .await?
            .into_iter()
            .find(|linked| linked.account_hmac == account_hmac(keys, &number))
            .ok_or(ExchangeError::Forbidden),
    }
}

/// The one dedicated account of a foreign customer, created from `dedicated_account_ref` on first use.
pub async fn ensure_dedicated(
    db: &Db,
    keys: &PiiKeys,
    account: &Account,
) -> Result<ClientBankAccount> {
    if let Some(existing) = bank_accounts(db, keys, account.id)
        .await?
        .into_iter()
        .find(|row| row.kind == "dedicated")
    {
        return Ok(existing);
    }
    if account.status != AccountStatus::Approved {
        return Err(ExchangeError::AccountNotApproved);
    }
    let reference = profile_field(db, keys, account.id, &["dedicated_account_ref"])
        .await?
        .ok_or(ExchangeError::DedicatedAccountInvalid)?;
    let number = digits(&reference);
    if !valid_account_number(&number) {
        return Err(ExchangeError::DedicatedAccountInvalid);
    }
    let name = profile_name(db, keys, account.id).await?;
    sqlx::query(
        r#"
        INSERT INTO client_bank_accounts (venue_id, account_id, kind, account_ciphertext, account_hmac, name_hmac, bank_code)
        VALUES ($1, $2, 'dedicated', $3, $4, $5, 'dedicated')
        ON CONFLICT DO NOTHING
        "#,
    )
    .bind(crate::venue::id())
    .bind(account.id)
    .bind(keys.seal(number.as_bytes())?)
    .bind(account_hmac(keys, &number))
    .bind(name_hmac(keys, &name))
    .execute(&db.postgres)
    .await?;
    bank_accounts(db, keys, account.id)
        .await?
        .into_iter()
        .find(|row| row.kind == "dedicated")
        .ok_or(ExchangeError::DedicatedAccountInvalid)
}

/// `EX` + 10 Crockford characters, issued once per account.
pub async fn payment_reference(db: &Db, account_id: Uuid) -> Result<String> {
    let venue_id = crate::venue::id();
    loop {
        if let Some(code) = sqlx::query_scalar::<_, String>(
            "SELECT code FROM payment_references WHERE account_id = $1",
        )
        .bind(account_id)
        .fetch_optional(&db.postgres)
        .await?
        {
            return Ok(code);
        }
        let code: String = {
            let mut rng = rand::thread_rng();
            let tail: String = (0..10)
                .map(|_| CROCKFORD[rng.gen_range(0..CROCKFORD.len())] as char)
                .collect();
            format!("EX{tail}")
        };
        sqlx::query(
            "INSERT INTO payment_references (account_id, venue_id, code) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(account_id)
        .bind(venue_id)
        .bind(&code)
        .execute(&db.postgres)
        .await?;
    }
}

pub async fn insert_venue_bank_account(
    db: &Db,
    keys: &PiiKeys,
    purpose: &str,
    account_number: &str,
) -> Result<Uuid> {
    let number = digits(account_number);
    if !valid_account_number(&number) {
        return Err(ExchangeError::InvalidParameter {
            message: "account number must have 6 to 20 digits".to_string(),
        });
    }
    Ok(sqlx::query_scalar(
        "INSERT INTO venue_bank_accounts (venue_id, purpose, account_ciphertext, account_hmac)
         VALUES ($1, $2::bank_purpose, $3, $4) RETURNING id",
    )
    .bind(crate::venue::id())
    .bind(purpose)
    .bind(keys.seal(number.as_bytes())?)
    .bind(account_hmac(keys, &number))
    .fetch_one(&db.postgres)
    .await?)
}

pub const VENUE_BANK_PURPOSES: [&str; 3] = ["client", "fee_tax", "house"];

pub fn is_venue_bank_purpose(purpose: &str) -> bool {
    VENUE_BANK_PURPOSES.contains(&purpose)
}

/// Last four digits of each declared venue account. Missing purposes are omitted.
pub async fn venue_bank_last4(db: &Db, keys: &PiiKeys) -> Result<Vec<(String, String)>> {
    let rows = sqlx::query(
        "SELECT purpose::TEXT AS purpose, account_ciphertext
         FROM venue_bank_accounts WHERE venue_id = $1",
    )
    .bind(crate::venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let mut out = Vec::new();
    for row in rows {
        let purpose: String = row.get("purpose");
        let ciphertext: Vec<u8> = row.get("account_ciphertext");
        let number = keys.open_string(&ciphertext)?;
        let last4 = number
            .chars()
            .rev()
            .take(4)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        out.push((purpose, last4));
    }
    Ok(out)
}

/// Seal the number, then record it through the two-legal ops function.
pub async fn insert_venue_bank_account_ops(
    db: &Db,
    keys: &PiiKeys,
    purpose: &str,
    account_number: &str,
    actor_a: Uuid,
    actor_b: Uuid,
    reason: &str,
) -> Result<Uuid> {
    if !is_venue_bank_purpose(purpose) {
        return Err(ExchangeError::InvalidParameter {
            message: "purpose must be client, fee_tax, or house".to_string(),
        });
    }
    let number = digits(account_number);
    if !valid_account_number(&number) {
        return Err(ExchangeError::InvalidParameter {
            message: "account number must have 6 to 20 digits".to_string(),
        });
    }
    sqlx::query_scalar("SELECT venue_bank_insert_ops($1, $2::bank_purpose, $3, $4, $5, $6, $7)")
        .bind(crate::venue::id())
        .bind(purpose)
        .bind(keys.seal(number.as_bytes())?)
        .bind(account_hmac(keys, &number))
        .bind(actor_a)
        .bind(actor_b)
        .bind(reason)
        .fetch_one(&db.postgres)
        .await
        .map_err(ExchangeError::from_raised)
}

/// Digits of the venue bank account with `purpose = client`, for deposit instructions.
pub async fn venue_client_account_number(db: &Db, keys: &PiiKeys) -> Result<String> {
    venue_account_number(db, keys, "client").await
}

/// Digits of one declared venue account. Used by `fiatd` when it asks the bank for a statement.
pub async fn venue_account_number(db: &Db, keys: &PiiKeys, purpose: &str) -> Result<String> {
    if !is_venue_bank_purpose(purpose) {
        return Err(ExchangeError::InvalidParameter {
            message: "purpose must be client, fee_tax, or house".to_string(),
        });
    }
    let ciphertext: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT account_ciphertext FROM venue_bank_accounts
         WHERE venue_id = $1 AND purpose = $2::bank_purpose",
    )
    .bind(crate::venue::id())
    .bind(purpose)
    .fetch_optional(&db.postgres)
    .await?;
    let ciphertext = ciphertext.ok_or(ExchangeError::FiatIncomplete)?;
    Ok(keys.open_string(&ciphertext)?)
}

/// One normalized statement line from a bank feed.
#[derive(Debug, Clone)]
pub struct StatementLine {
    pub bank_ref: String,
    /// Positive is money in.
    pub amount: i128,
    pub narrative: String,
    pub counterparty_account: Option<String>,
    pub counterparty_name: Option<String>,
    pub reported_balance: Option<i128>,
    /// `settled` or `rejected` for a payment the venue sent.
    pub outcome: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub statement_line_id: Option<Uuid>,
    pub status: String,
}

/// Source of statement lines for `fiatd`.
#[allow(async_fn_in_trait)]
pub trait BankFeed {
    async fn fetch(&self, db: &Db) -> Result<Vec<(String, StatementLine)>>;
}

/// The scripted feed: tests import lines themselves through [`sim_statement`].
pub struct Scripted;

impl BankFeed for Scripted {
    async fn fetch(&self, _db: &Db) -> Result<Vec<(String, StatementLine)>> {
        Ok(Vec::new())
    }
}

/// Live source selected by staff. No row means `fiatd` imports nothing.
pub struct LiveFeed;

impl BankFeed for LiveFeed {
    async fn fetch(&self, db: &Db) -> Result<Vec<(String, StatementLine)>> {
        feed::fetch_live(db).await
    }
}

/// Import one line into the venue bank account of `purpose`. A line seen before is skipped.
async fn house_credit_owner(
    tx: &mut Transaction<'_, Postgres>,
    venue_id: &str,
    narrative: &str,
    counterparty: Option<&[u8]>,
) -> Result<Option<Uuid>> {
    let rows = sqlx::query(
        "SELECT account_id, reference, bank_hmac FROM house_deposit_refs WHERE venue_id = $1",
    )
    .bind(venue_id)
    .fetch_all(&mut **tx)
    .await?;
    let upper = narrative.to_ascii_uppercase();
    for row in rows {
        let reference: String = row.get("reference");
        let account: Uuid = row.get("account_id");
        let bank: Option<Vec<u8>> = row.try_get("bank_hmac").unwrap_or(None);
        if !reference.is_empty() && upper.contains(&reference.to_ascii_uppercase()) {
            return Ok(Some(account));
        }
        if bank
            .as_deref()
            .is_some_and(|want| counterparty == Some(want))
        {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

pub async fn import_line(
    db: &Db,
    keys: &PiiKeys,
    purpose: &str,
    line: &StatementLine,
) -> Result<Imported> {
    let venue_id = crate::venue::id();
    if line.amount == 0 {
        return Err(ExchangeError::InvalidAmount);
    }
    let controls = policy::controls(&db.postgres, venue_id, VND)
        .await?
        .ok_or(ExchangeError::FiatDisabled)?;
    let bank_account_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM venue_bank_accounts WHERE venue_id = $1 AND purpose = $2::bank_purpose",
    )
    .bind(venue_id)
    .bind(purpose)
    .fetch_optional(&db.postgres)
    .await?
    .ok_or(ExchangeError::FiatIncomplete)?;

    let counterparty_digits = line
        .counterparty_account
        .as_deref()
        .map(digits)
        .filter(|value| !value.is_empty());
    let counterparty_account = counterparty_digits
        .as_deref()
        .map(|raw| account_hmac(keys, raw));
    let counterparty_account_ciphertext = counterparty_digits
        .as_deref()
        .map(|raw| keys.seal(raw.as_bytes()))
        .transpose()?;
    let counterparty_name = line
        .counterparty_name
        .as_deref()
        .map(|raw| name_hmac(keys, raw));
    let counterparty_name_ciphertext = line
        .counterparty_name
        .as_deref()
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .map(|raw| keys.seal(raw.as_bytes()))
        .transpose()?;

    let mut tx = db.begin_transaction().await?;
    let duplicate: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM bank_statement_lines WHERE venue_bank_account_id = $1 AND bank_ref = $2",
    )
    .bind(bank_account_id)
    .bind(&line.bank_ref)
    .fetch_optional(&mut *tx)
    .await?;
    if duplicate.is_some() {
        tx.commit().await?;
        return Ok(Imported {
            statement_line_id: None,
            status: "duplicate".to_string(),
        });
    }

    enum Plan {
        Imported,
        Unmatched,
        Credit {
            owner: Uuid,
        },
        HouseCredit {
            owner: Uuid,
        },
        Settle {
            withdrawal_id: Uuid,
            owner: Uuid,
            amount: u128,
        },
        RefundSettle {
            action_id: Uuid,
            inbound_line_id: Uuid,
            amount: u128,
        },
        RefundReject {
            action_id: Uuid,
            inbound_line_id: Uuid,
        },
        Exception {
            withdrawal_id: Option<Uuid>,
            reason: &'static str,
            status: &'static str,
        },
    }

    let plan = if purpose == "house" && line.amount > 0 {
        match house_credit_owner(
            &mut tx,
            venue_id,
            &line.narrative,
            counterparty_account.as_deref(),
        )
        .await?
        {
            Some(owner) => Plan::HouseCredit { owner },
            None => Plan::Unmatched,
        }
    } else if purpose != "client" {
        Plan::Imported
    } else if line.amount > 0 {
        match credit_owner(
            &mut tx,
            counterparty_account.as_deref(),
            counterparty_name.as_deref(),
            &line.narrative,
        )
        .await?
        {
            Some(owner) if controls.credits_enabled => Plan::Credit { owner },
            _ => Plan::Unmatched,
        }
    } else if let Some(refund) = unmatched::open_refund(&mut tx, venue_id, &line.narrative).await? {
        let paid = u128::try_from(-line.amount).map_err(|_| ExchangeError::InvalidAmount)?;
        if line.outcome.as_deref() == Some("rejected") || refund.amount != paid {
            Plan::RefundReject {
                action_id: refund.action_id,
                inbound_line_id: refund.inbound_line_id,
            }
        } else {
            Plan::RefundSettle {
                action_id: refund.action_id,
                inbound_line_id: refund.inbound_line_id,
                amount: refund.amount,
            }
        }
    } else {
        let paid = u128::try_from(-line.amount).map_err(|_| ExchangeError::InvalidAmount)?;
        let found = sqlx::query(
            r#"
            SELECT w.id, w.account_id, w.amount::TEXT AS amount
            FROM withdrawal_requests w
            JOIN payment_instructions p ON p.withdrawal_id = w.id
            WHERE w.venue_id = $1 AND w.token_ticker = 'VND' AND w.status = 'approved'
              AND position(p.reference_code IN upper($2)) > 0
            ORDER BY w.created_at
            LIMIT 1
            FOR UPDATE OF w
            "#,
        )
        .bind(venue_id)
        .bind(&line.narrative)
        .fetch_optional(&mut *tx)
        .await?;
        match found {
            None => Plan::Exception {
                withdrawal_id: None,
                reason: "no_matching_payment",
                status: "unmatched",
            },
            Some(row) => {
                let withdrawal_id: Uuid = row.try_get("id")?;
                let owner: Uuid = row.try_get("account_id")?;
                let amount = crate::custody::atoms(&row, "amount")?;
                match line.outcome.as_deref() {
                    Some("rejected") => Plan::Exception {
                        withdrawal_id: Some(withdrawal_id),
                        reason: "bank_rejected",
                        status: "rejected",
                    },
                    _ if amount != paid => Plan::Exception {
                        withdrawal_id: Some(withdrawal_id),
                        reason: "amount_mismatch",
                        status: "unmatched",
                    },
                    _ => Plan::Settle {
                        withdrawal_id,
                        owner,
                        amount,
                    },
                }
            }
        }
    };

    let status = match &plan {
        Plan::Imported => "imported",
        Plan::Unmatched => "unmatched",
        Plan::Credit { .. } | Plan::HouseCredit { .. } => "credited",
        Plan::Settle { .. } | Plan::RefundSettle { .. } => "settled",
        Plan::RefundReject { .. } => "rejected",
        Plan::Exception { status, .. } => status,
    };
    let line_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO bank_statement_lines (
            venue_bank_account_id, bank_ref, amount, narrative, counterparty_account_hmac,
            counterparty_name_hmac, counterparty_account_ciphertext, counterparty_name_ciphertext,
            reported_balance, status
        )
        VALUES ($1, $2, $3::numeric, $4, $5, $6, $7, $8, $9::numeric, $10)
        RETURNING id
        "#,
    )
    .bind(bank_account_id)
    .bind(&line.bank_ref)
    .bind(line.amount.to_string())
    .bind(&line.narrative)
    .bind(&counterparty_account)
    .bind(&counterparty_name)
    .bind(&counterparty_account_ciphertext)
    .bind(&counterparty_name_ciphertext)
    .bind(line.reported_balance.map(|value| value.to_string()))
    .bind(status)
    .fetch_one(&mut *tx)
    .await?;

    let ledger = |account: LedgerAccount, owner: Option<Uuid>, amount: u128, debit: bool| {
        let line = if debit {
            LedgerLine::debit(account, owner, VND, amount)
        } else {
            LedgerLine::credit(account, owner, VND, amount)
        };
        line.with_statement_line(line_id)
    };
    if purpose == "client" && line.amount > 0 {
        let amount = u128::try_from(line.amount).map_err(|_| ExchangeError::InvalidAmount)?;
        let tx_id = Uuid::new_v4();
        let mut lines = vec![
            ledger(LedgerAccount::BankClient, None, amount, true).with_code("fiat_seen"),
            ledger(LedgerAccount::Suspense, None, amount, false).with_code("fiat_seen"),
        ];
        if let Plan::Credit { owner } = &plan {
            lines
                .push(ledger(LedgerAccount::Suspense, None, amount, true).with_code("fiat_credit"));
            lines.push(
                ledger(LedgerAccount::ClientAvailable, Some(*owner), amount, false)
                    .with_code("fiat_credit"),
            );
        }
        db.post_ledger(&mut tx, tx_id, Uuid::new_v4(), "fiat_seen", &lines)
            .await?;
        if let Plan::Credit { owner } = &plan {
            notify::notify(
                &mut tx,
                *owner,
                notify::event("deposit", line_id, VND, amount, "credited", None),
            )
            .await?;
        }
    }
    if purpose == "house" && line.amount > 0 {
        let amount = u128::try_from(line.amount).map_err(|_| ExchangeError::InvalidAmount)?;
        let tx_id = Uuid::new_v4();
        let mut lines = vec![
            ledger(LedgerAccount::BankHouse, None, amount, true).with_code("house_seen"),
            ledger(LedgerAccount::Suspense, None, amount, false).with_code("house_seen"),
        ];
        if let Plan::HouseCredit { owner } = &plan {
            lines.push(
                ledger(LedgerAccount::Suspense, None, amount, true).with_code("house_credit"),
            );
            lines.push(
                ledger(LedgerAccount::House, Some(*owner), amount, false).with_code("house_credit"),
            );
        }
        db.post_ledger(&mut tx, tx_id, Uuid::new_v4(), "house_seen", &lines)
            .await?;
    }
    match &plan {
        Plan::Settle {
            withdrawal_id,
            owner,
            amount,
        } => {
            db.post_ledger(
                &mut tx,
                Uuid::new_v4(),
                Uuid::new_v4(),
                "fiat_settle",
                &[
                    LedgerLine::debit(LedgerAccount::ClientLocked, Some(*owner), VND, *amount)
                        .with_withdrawal(*withdrawal_id),
                    LedgerLine::credit(LedgerAccount::BankClient, None, VND, *amount)
                        .with_withdrawal(*withdrawal_id),
                ],
            )
            .await?;
            sqlx::query("UPDATE withdrawal_requests SET status = 'final' WHERE id = $1")
                .bind(withdrawal_id)
                .execute(&mut *tx)
                .await?;
            notify::notify(
                &mut tx,
                *owner,
                notify::event("withdrawal", *withdrawal_id, VND, *amount, "final", None),
            )
            .await?;
        }
        Plan::RefundSettle {
            action_id,
            inbound_line_id,
            amount,
        } => {
            db.post_ledger(
                &mut tx,
                Uuid::new_v4(),
                Uuid::new_v4(),
                "fiat_return",
                &[
                    LedgerLine::debit(LedgerAccount::Suspense, None, VND, *amount)
                        .with_statement_line(*inbound_line_id)
                        .with_code("fiat_return"),
                    LedgerLine::credit(LedgerAccount::BankClient, None, VND, *amount)
                        .with_statement_line(*inbound_line_id)
                        .with_code("fiat_return"),
                ],
            )
            .await?;
            sqlx::query("UPDATE bank_statement_lines SET status = 'returned' WHERE id = $1")
                .bind(inbound_line_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE fiat_unmatched_actions SET status = 'returned' WHERE id = $1")
                .bind(action_id)
                .execute(&mut *tx)
                .await?;
        }
        Plan::RefundReject {
            action_id,
            inbound_line_id,
        } => {
            sqlx::query("UPDATE bank_statement_lines SET status = 'unmatched' WHERE id = $1")
                .bind(inbound_line_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE fiat_unmatched_actions SET status = 'rejected' WHERE id = $1")
                .bind(action_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO fiat_exceptions (withdrawal_id, statement_line_id, reason) VALUES (NULL, $1, $2)",
            )
            .bind(line_id)
            .bind("refund_rejected")
            .execute(&mut *tx)
            .await?;
        }
        Plan::Exception {
            withdrawal_id,
            reason,
            ..
        } => {
            sqlx::query("INSERT INTO fiat_exceptions (withdrawal_id, statement_line_id, reason) VALUES ($1, $2, $3)")
                .bind(withdrawal_id)
                .bind(line_id)
                .bind(reason)
                .execute(&mut *tx)
                .await?;
        }
        _ => {}
    }
    tx.commit().await?;
    Ok(Imported {
        statement_line_id: Some(line_id),
        status: status.to_string(),
    })
}

/// The approved owner whose linked or dedicated account, holder name and reference all match.
async fn credit_owner(
    tx: &mut Transaction<'_, Postgres>,
    account_hmac: Option<&[u8]>,
    name_hmac: Option<&[u8]>,
    narrative: &str,
) -> Result<Option<Uuid>> {
    let (Some(account_hmac), Some(name_hmac)) = (account_hmac, name_hmac) else {
        return Ok(None);
    };
    let row = sqlx::query(
        r#"
        SELECT c.account_id, c.kind, c.name_hmac, a.status::TEXT AS status,
               a.investor_class::TEXT AS investor_class, r.code
        FROM client_bank_accounts c
        JOIN accounts a ON a.id = c.account_id
        LEFT JOIN payment_references r ON r.account_id = c.account_id
        WHERE c.venue_id = $1 AND c.account_hmac = $2
        "#,
    )
    .bind(crate::venue::id())
    .bind(account_hmac)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let stored_name: Vec<u8> = row.try_get("name_hmac")?;
    let status: String = row.try_get("status")?;
    let kind: String = row.try_get("kind")?;
    let class: Option<String> = row.try_get("investor_class")?;
    let code: Option<String> = row.try_get("code")?;
    let reference_ok = code.is_some_and(|code| narrative.to_ascii_uppercase().contains(&code));
    let kind_ok = if class.as_deref() == Some("foreign") {
        kind == "dedicated"
    } else {
        kind == "linked"
    };
    if stored_name.as_slice() != name_hmac || status != "approved" || !reference_ok || !kind_ok {
        return Ok(None);
    }
    Ok(Some(row.try_get("account_id")?))
}

/// Test bank feed: the same import `fiatd` runs. Never credits without a full match.
#[cfg(feature = "test-tools")]
pub async fn sim_statement(
    db: &Db,
    keys: &PiiKeys,
    purpose: &str,
    line: &StatementLine,
) -> Result<Imported> {
    import_line(db, keys, purpose, line).await
}

/// Release a VND withdrawal the bank did not pay (`fiat_release`). Refused once a settled line exists.
pub async fn release(db: &Db, withdrawal_id: Uuid, actor: Uuid) -> Result<()> {
    let mut tx = db.begin_transaction().await?;
    let row = sqlx::query(
        "SELECT account_id, amount::TEXT AS amount, status::TEXT AS status, token_ticker, venue_id
         FROM withdrawal_requests WHERE id = $1 FOR UPDATE",
    )
    .bind(withdrawal_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ExchangeError::InvalidParameter {
        message: "withdrawal not found".to_string(),
    })?;
    let status: String = row.try_get("status")?;
    let token: String = row.try_get("token_ticker")?;
    let venue_id: String = row.try_get("venue_id")?;
    if token != VND || status != "approved" || venue_id != crate::venue::id() {
        return Err(ExchangeError::InvalidParameter {
            message: "only an unpaid VND withdrawal can be released".to_string(),
        });
    }
    let settled: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ledger_entries WHERE withdrawal_id = $1 AND business_code = 'fiat_settle')",
    )
    .bind(withdrawal_id)
    .fetch_one(&mut *tx)
    .await?;
    if settled {
        return Err(ExchangeError::InvalidParameter {
            message: "withdrawal already settled".to_string(),
        });
    }
    let owner: Uuid = row.try_get("account_id")?;
    let amount = crate::custody::atoms(&row, "amount")?;
    db.post_ledger(
        &mut tx,
        Uuid::new_v4(),
        Uuid::new_v4(),
        "withdrawal_release",
        &[
            LedgerLine::debit(LedgerAccount::ClientLocked, Some(owner), VND, amount)
                .with_withdrawal(withdrawal_id),
            LedgerLine::credit(LedgerAccount::ClientAvailable, Some(owner), VND, amount)
                .with_withdrawal(withdrawal_id),
        ],
    )
    .await?;
    sqlx::query("UPDATE withdrawal_requests SET status = 'rejected' WHERE id = $1")
        .bind(withdrawal_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO audit_log (actor_account_id, action, detail) VALUES (NULL, 'fiat_release', $1)")
        .bind(serde_json::json!({ "withdrawal_id": withdrawal_id, "staff_id": actor, "status": "rejected" }))
        .execute(&mut *tx)
        .await?;
    notify::notify(
        &mut tx,
        owner,
        notify::event("withdrawal", withdrawal_id, VND, amount, "rejected", None),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct BankRecon {
    pub bank_balance: i128,
    pub bank_net: i128,
    pub bank_gap: i128,
    pub claim_gap: i128,
    pub clean: bool,
    pub reason: Option<String>,
    pub unmatched: i64,
}

/// VND reconciliation (spec C 5.5). Writes one row each run and halts VND on a dirty one.
pub async fn reconcile(db: &Db) -> Result<Option<BankRecon>> {
    let venue_id = crate::venue::id();
    if policy::controls(&db.postgres, venue_id, VND)
        .await?
        .is_none()
    {
        return Ok(None);
    }
    let mut tx = db.begin_transaction().await?;
    let row = sqlx::query(
        r#"
        SELECT
            COALESCE((SELECT SUM(l.amount) FROM bank_statement_lines l
                      JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
                      WHERE v.venue_id = $1 AND v.purpose = 'client' AND l.status <> 'rejected'), 0)::TEXT AS bank_balance,
            COALESCE((SELECT SUM(debit - credit) FROM ledger_entries
                      WHERE venue_id = $1 AND token_ticker = 'VND' AND account = 'bank_client'), 0)::TEXT AS bank_net,
            (COALESCE((SELECT SUM(credit - debit) FROM ledger_entries
                      WHERE venue_id = $1 AND token_ticker = 'VND'
                        AND (account IN ('client_available', 'client_locked')
                             OR (account = 'suspense' AND COALESCE(business_code, '') NOT IN ('house_seen', 'house_credit')))), 0)
             + COALESCE((SELECT owed_to_house FROM pool_positions WHERE venue_id = $1 AND token_ticker = 'VND'), 0))::TEXT AS claims,
            COALESCE((SELECT SUM(debit - credit) FROM ledger_entries
                      WHERE venue_id = $1 AND token_ticker = 'VND' AND account = 'shortfall'), 0)::TEXT AS shortfall,
            (SELECT COUNT(*) FROM bank_statement_lines l
             JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
             WHERE v.venue_id = $1 AND l.status IN ('unmatched', 'returning')) AS unmatched
        "#,
    )
    .bind(venue_id)
    .fetch_one(&mut *tx)
    .await?;
    let bank_balance = crate::custody::signed_atoms(&row, "bank_balance")?;
    let bank_net = crate::custody::signed_atoms(&row, "bank_net")?;
    let claims = crate::custody::signed_atoms(&row, "claims")?;
    let shortfall = crate::custody::signed_atoms(&row, "shortfall")?;
    let unmatched: i64 = row.try_get("unmatched")?;

    let reported = sqlx::query(
        r#"
        SELECT l.reported_balance::TEXT AS reported,
               (SELECT COALESCE(SUM(x.amount), 0) FROM bank_statement_lines x
                WHERE x.venue_bank_account_id = l.venue_bank_account_id AND x.status <> 'rejected'
                  AND x.imported_at <= l.imported_at)::TEXT AS running
        FROM bank_statement_lines l
        JOIN venue_bank_accounts v ON v.id = l.venue_bank_account_id
        WHERE v.venue_id = $1 AND v.purpose = 'client' AND l.reported_balance IS NOT NULL
        ORDER BY l.imported_at DESC
        LIMIT 1
        "#,
    )
    .bind(venue_id)
    .fetch_optional(&mut *tx)
    .await?;
    let statement_ok = match reported {
        Some(row) => {
            crate::custody::signed_atoms(&row, "reported")?
                == crate::custody::signed_atoms(&row, "running")?
        }
        None => true,
    };

    let bank_gap = bank_balance - bank_net;
    let claim_gap = claims - bank_net;
    let mut reasons = Vec::new();
    if bank_gap != 0 {
        reasons.push("bank_gap");
    }
    if claim_gap > 0 {
        reasons.push("claim_gap");
    }
    if shortfall != 0 {
        reasons.push("shortfall");
    }
    if !statement_ok {
        reasons.push("statement_balance");
    }
    let clean = reasons.is_empty();
    let reason = (!clean).then(|| reasons.join(","));
    sqlx::query(
        "INSERT INTO reconciliations (venue_id, token_ticker, chain_or_bank_balance, custody_or_bank_net, claim_gap, clean, reason)
         VALUES ($1, 'VND', $2::numeric, $3::numeric, $4::numeric, $5, $6)",
    )
    .bind(venue_id)
    .bind(bank_balance.to_string())
    .bind(bank_net.to_string())
    .bind(claim_gap.to_string())
    .bind(clean)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if let Some(reason) = &reason {
        policy::record_halt(&mut tx, VND, true, reason).await?;
    }
    tx.commit().await?;
    crate::metrics::set_fiat_unmatched(unmatched);
    Ok(Some(BankRecon {
        bank_balance,
        bank_net,
        bank_gap,
        claim_gap,
        clean,
        reason,
        unmatched,
    }))
}

/// One `fiatd` pass: import what the feed has, then reconcile.
pub async fn tick<F: BankFeed>(db: &Db, keys: &PiiKeys, feed: &F) -> Result<Option<BankRecon>> {
    for (purpose, line) in feed.fetch(db).await? {
        import_line(db, keys, &purpose, &line).await?;
    }
    crate::ops::post_ready(db).await?;
    reconcile(db).await
}
