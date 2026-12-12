use std::collections::BTreeSet;

use chrono::Utc;
use sqlx::Row;
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::{ExchangeError, Result};
use crate::models::domain::Balance;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedgerAccount {
    ClientAvailable,
    ClientLocked,
    Fee,
    Opening,
    Tax,
    Suspense,
    ClientCustody,
    WithdrawalBroadcast,
    OperatingFloat,
    Shortfall,
    NetworkFee,
    BankClient,
    BankFeeTax,
    House,
    HouseLocked,
    HouseCustody,
    BankHouse,
}

/// Who may own a line of a ledger account (spec C 5.1 and section 14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Required,
    Forbidden,
    Optional,
}

impl LedgerAccount {
    pub fn as_str(self) -> &'static str {
        match self {
            LedgerAccount::ClientAvailable => "client_available",
            LedgerAccount::ClientLocked => "client_locked",
            LedgerAccount::Fee => "fee",
            LedgerAccount::Opening => "opening",
            LedgerAccount::Tax => "tax",
            LedgerAccount::Suspense => "suspense",
            LedgerAccount::ClientCustody => "client_custody",
            LedgerAccount::WithdrawalBroadcast => "withdrawal_broadcast",
            LedgerAccount::OperatingFloat => "operating_float",
            LedgerAccount::Shortfall => "shortfall",
            LedgerAccount::NetworkFee => "network_fee",
            LedgerAccount::BankClient => "bank_client",
            LedgerAccount::BankFeeTax => "bank_fee_tax",
            LedgerAccount::House => "house",
            LedgerAccount::HouseLocked => "house_locked",
            LedgerAccount::HouseCustody => "house_custody",
            LedgerAccount::BankHouse => "bank_house",
        }
    }

    fn owner(self) -> Owner {
        match self {
            LedgerAccount::ClientAvailable
            | LedgerAccount::ClientLocked
            | LedgerAccount::WithdrawalBroadcast
            | LedgerAccount::Shortfall
            | LedgerAccount::House
            | LedgerAccount::HouseLocked => Owner::Required,
            LedgerAccount::Suspense => Owner::Optional,
            LedgerAccount::Fee
            | LedgerAccount::Opening
            | LedgerAccount::Tax
            | LedgerAccount::ClientCustody
            | LedgerAccount::OperatingFloat
            | LedgerAccount::NetworkFee
            | LedgerAccount::BankClient
            | LedgerAccount::BankFeeTax
            | LedgerAccount::HouseCustody
            | LedgerAccount::BankHouse => Owner::Forbidden,
        }
    }

    /// Accounts mirrored in `balance_projections`.
    fn projects(self) -> bool {
        matches!(
            self,
            LedgerAccount::ClientAvailable
                | LedgerAccount::ClientLocked
                | LedgerAccount::WithdrawalBroadcast
                | LedgerAccount::House
                | LedgerAccount::HouseLocked
        )
    }
}

#[derive(Debug, Clone)]
pub struct LedgerLine {
    pub account: LedgerAccount,
    pub owner_account_id: Option<Uuid>,
    pub token_ticker: String,
    pub debit: u128,
    pub credit: u128,
    pub trade_id: Option<Uuid>,
    pub chain_transfer_id: Option<Uuid>,
    pub withdrawal_id: Option<Uuid>,
    pub statement_line_id: Option<Uuid>,
    /// Overrides the command-level code passed to `post_ledger`.
    pub business_code: Option<&'static str>,
}

impl LedgerLine {
    fn new(
        account: LedgerAccount,
        owner: Option<Uuid>,
        token: String,
        debit: u128,
        credit: u128,
    ) -> Self {
        Self {
            account,
            owner_account_id: owner,
            token_ticker: token,
            debit,
            credit,
            trade_id: None,
            chain_transfer_id: None,
            withdrawal_id: None,
            statement_line_id: None,
            business_code: None,
        }
    }

    pub fn debit(
        account: LedgerAccount,
        owner: Option<Uuid>,
        token: impl Into<String>,
        amount: u128,
    ) -> Self {
        Self::new(account, owner, token.into(), amount, 0)
    }

    pub fn credit(
        account: LedgerAccount,
        owner: Option<Uuid>,
        token: impl Into<String>,
        amount: u128,
    ) -> Self {
        Self::new(account, owner, token.into(), 0, amount)
    }

    pub fn with_trade(mut self, trade_id: Uuid) -> Self {
        self.trade_id = Some(trade_id);
        self
    }

    pub fn with_chain_transfer(mut self, chain_transfer_id: Uuid) -> Self {
        self.chain_transfer_id = Some(chain_transfer_id);
        self
    }

    pub fn with_withdrawal(mut self, withdrawal_id: Uuid) -> Self {
        self.withdrawal_id = Some(withdrawal_id);
        self
    }

    pub fn with_statement_line(mut self, statement_line_id: Uuid) -> Self {
        self.statement_line_id = Some(statement_line_id);
        self
    }

    pub fn with_code(mut self, business_code: &'static str) -> Self {
        self.business_code = Some(business_code);
        self
    }
}

/// Lock the `(account_id, token_ticker)` projection rows touched by a posting, inserting a zero
/// row where none exists. Callers that read `available` first lock the same rows through this
/// function, so the engine and the withdrawal gate never both spend one balance.
/// Rows are locked in `account_id`, then `token_ticker` order.
pub async fn lock_balance_projections(
    tx: &mut Transaction<'_, Postgres>,
    pairs: impl IntoIterator<Item = (Uuid, String)>,
) -> Result<Vec<Balance>> {
    let ordered: BTreeSet<(Uuid, String)> = pairs.into_iter().collect();
    let mut balances = Vec::with_capacity(ordered.len());
    for (account_id, token_ticker) in ordered {
        balances.push(lock_balance_projection(tx, account_id, &token_ticker).await?);
    }
    Ok(balances)
}

/// One projection row, locked `FOR UPDATE` for the rest of the transaction.
pub async fn lock_balance_projection(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
    token_ticker: &str,
) -> Result<Balance> {
    sqlx::query(
        r#"
        INSERT INTO balance_projections (account_id, token_ticker, available, locked, withdrawing, updated_at)
        VALUES ($1, $2, 0, 0, 0, $3)
        ON CONFLICT (account_id, token_ticker) DO NOTHING
        "#,
    )
    .bind(account_id)
    .bind(token_ticker)
    .bind(Utc::now())
    .execute(&mut **tx)
    .await?;
    let row = sqlx::query(
        r#"
        SELECT available::TEXT AS available, locked::TEXT AS locked, withdrawing::TEXT AS withdrawing, updated_at
        FROM balance_projections
        WHERE account_id = $1 AND token_ticker = $2
        FOR UPDATE
        "#,
    )
    .bind(account_id)
    .bind(token_ticker)
    .fetch_one(&mut **tx)
    .await?;
    let parse = |column: &str| -> Result<u128> {
        let text: String = row.get(column);
        text.parse()
            .map_err(|_| ExchangeError::Internal(format!("projection {column} is not an integer")))
    };
    Ok(Balance {
        account_id,
        token_ticker: token_ticker.to_string(),
        available: parse("available")?,
        locked: parse("locked")?,
        withdrawing: parse("withdrawing")?,
        updated_at: row.get("updated_at"),
    })
}

impl Db {
    pub async fn post_ledger(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        tx_id: Uuid,
        command_id: Uuid,
        business_code: &str,
        lines: &[LedgerLine],
    ) -> Result<()> {
        for line in lines {
            if line.debit > 0 && line.credit > 0 {
                return Err(ExchangeError::InvalidParameter {
                    message: "ledger line has both sides".to_string(),
                });
            }
            let owner_ok = match line.account.owner() {
                Owner::Required => line.owner_account_id.is_some(),
                Owner::Forbidden => line.owner_account_id.is_none(),
                Owner::Optional => true,
            };
            if !owner_ok {
                return Err(ExchangeError::InvalidParameter {
                    message: "ledger owner does not match the account".to_string(),
                });
            }
        }

        let touched = lines
            .iter()
            .filter(|line| line.account.projects() && (line.debit > 0 || line.credit > 0))
            .filter_map(|line| {
                line.owner_account_id
                    .map(|owner| (owner, line.token_ticker.clone()))
            });
        lock_balance_projections(tx, touched).await?;

        for line in lines {
            if line.debit == 0 && line.credit == 0 {
                continue;
            }
            sqlx::query(
                r#"
                INSERT INTO ledger_entries (
                    venue_id, tx_id, account, owner_account_id, token_ticker,
                    debit, credit, business_code, command_id, trade_id,
                    chain_transfer_id, withdrawal_id, statement_line_id
                )
                VALUES ($1, $2, $3::ledger_account, $4, $5, $6::numeric, $7::numeric, $8, $9, $10, $11, $12, $13)
                "#,
            )
            .bind(crate::venue::id())
            .bind(tx_id)
            .bind(line.account.as_str())
            .bind(line.owner_account_id)
            .bind(&line.token_ticker)
            .bind(line.debit.to_string())
            .bind(line.credit.to_string())
            .bind(line.business_code.unwrap_or(business_code))
            .bind(command_id)
            .bind(line.trade_id)
            .bind(line.chain_transfer_id)
            .bind(line.withdrawal_id)
            .bind(line.statement_line_id)
            .execute(&mut **tx)
            .await?;

            if line.account.projects() {
                self.apply_projection(tx, line).await?;
            }
        }
        Ok(())
    }

    async fn apply_projection(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        line: &LedgerLine,
    ) -> Result<()> {
        let account_id = line
            .owner_account_id
            .ok_or_else(|| ExchangeError::InvalidParameter {
                message: "client ledger line has no owner".to_string(),
            })?;
        let now = Utc::now();
        let side = |account: LedgerAccount| -> (u128, u128) {
            if line.account == account {
                (line.debit, line.credit)
            } else {
                (0, 0)
            }
        };
        let (available_debit, available_credit) = if line.account == LedgerAccount::House {
            side(LedgerAccount::House)
        } else {
            side(LedgerAccount::ClientAvailable)
        };
        let (locked_debit, locked_credit) = if line.account == LedgerAccount::HouseLocked {
            side(LedgerAccount::HouseLocked)
        } else {
            side(LedgerAccount::ClientLocked)
        };
        let (withdrawing_debit, withdrawing_credit) = side(LedgerAccount::WithdrawalBroadcast);

        if available_debit > 0 || locked_debit > 0 || withdrawing_debit > 0 {
            let updated = sqlx::query(
                r#"
                UPDATE balance_projections
                SET available = available - $3::numeric,
                    locked = locked - $4::numeric,
                    withdrawing = withdrawing - $5::numeric,
                    updated_at = $6
                WHERE account_id = $1
                  AND token_ticker = $2
                  AND available >= $3::numeric
                  AND locked >= $4::numeric
                  AND withdrawing >= $5::numeric
                "#,
            )
            .bind(account_id)
            .bind(&line.token_ticker)
            .bind(available_debit.to_string())
            .bind(locked_debit.to_string())
            .bind(withdrawing_debit.to_string())
            .bind(now)
            .execute(&mut **tx)
            .await?;
            if updated.rows_affected() == 0 {
                let required = available_debit.max(locked_debit).max(withdrawing_debit);
                return Err(ExchangeError::InsufficientBalance {
                    token_ticker: line.token_ticker.clone(),
                    required,
                });
            }
        }

        if available_credit > 0 || locked_credit > 0 || withdrawing_credit > 0 {
            sqlx::query(
                r#"
                INSERT INTO balance_projections (account_id, token_ticker, available, locked, withdrawing, updated_at)
                VALUES ($1, $2, $3::numeric, $4::numeric, $5::numeric, $6)
                ON CONFLICT (account_id, token_ticker) DO UPDATE SET
                    available = balance_projections.available + EXCLUDED.available,
                    locked = balance_projections.locked + EXCLUDED.locked,
                    withdrawing = balance_projections.withdrawing + EXCLUDED.withdrawing,
                    updated_at = EXCLUDED.updated_at
                "#,
            )
            .bind(account_id)
            .bind(&line.token_ticker)
            .bind(available_credit.to_string())
            .bind(locked_credit.to_string())
            .bind(withdrawing_credit.to_string())
            .bind(now)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    /// True when the token is under custody on this venue: it has an asset policy, or it is
    /// `VND` and the bank gateway has been opened. The faucet never touches such a token.
    pub async fn is_custody_asset(&self, token_ticker: &str) -> Result<bool> {
        let found: Option<i32> = sqlx::query_scalar(
            r#"
            SELECT 1
            WHERE EXISTS (SELECT 1 FROM asset_policies WHERE venue_id = $1 AND token_ticker = $2)
               OR ($2 = 'VND' AND EXISTS (
                    SELECT 1 FROM asset_controls WHERE venue_id = $1 AND token_ticker = 'VND'
               ))
            "#,
        )
        .bind(crate::venue::id())
        .bind(token_ticker)
        .fetch_optional(&self.postgres)
        .await?;
        Ok(found.is_some())
    }

    /// Opening balance for the test faucet and for test setup. Writes a balanced pair.
    /// A custody asset is refused with `CUSTODY_ASSET` and no ledger line.
    pub async fn credit_opening(
        &self,
        account_id: Uuid,
        token_ticker: &str,
        amount: u128,
    ) -> Result<Balance> {
        self.get_token(token_ticker)
            .await
            .map_err(|_| ExchangeError::TokenNotFound {
                ticker: token_ticker.to_string(),
            })?;
        if self.is_custody_asset(token_ticker).await? {
            return Err(ExchangeError::CustodyAsset);
        }
        if amount == 0 {
            return self.get_balance(account_id, token_ticker).await;
        }
        let mut tx = self.begin_transaction().await?;
        let tx_id = Uuid::new_v4();
        let command_id = Uuid::new_v4();
        self.post_ledger(
            &mut tx,
            tx_id,
            command_id,
            "faucet",
            &[
                LedgerLine::debit(LedgerAccount::Opening, None, token_ticker, amount),
                LedgerLine::credit(
                    LedgerAccount::ClientAvailable,
                    Some(account_id),
                    token_ticker,
                    amount,
                ),
            ],
        )
        .await?;
        tx.commit().await?;
        self.get_balance(account_id, token_ticker).await
    }
}
