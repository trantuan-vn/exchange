use chrono::Utc;
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::{ExchangeError, Result};
use crate::models::domain::Balance;

#[derive(Debug, Clone, Copy)]
pub enum LedgerAccount {
    ClientAvailable,
    ClientLocked,
    Fee,
    Opening,
    Tax,
}

impl LedgerAccount {
    fn as_str(self) -> &'static str {
        match self {
            LedgerAccount::ClientAvailable => "client_available",
            LedgerAccount::ClientLocked => "client_locked",
            LedgerAccount::Fee => "fee",
            LedgerAccount::Opening => "opening",
            LedgerAccount::Tax => "tax",
        }
    }

    fn is_client(self) -> bool {
        matches!(self, LedgerAccount::ClientAvailable | LedgerAccount::ClientLocked)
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
    /// Overrides the command-level code passed to `post_ledger`.
    pub business_code: Option<&'static str>,
}

impl LedgerLine {
    pub fn debit(
        account: LedgerAccount,
        owner: Option<Uuid>,
        token: impl Into<String>,
        amount: u128,
    ) -> Self {
        Self {
            account,
            owner_account_id: owner,
            token_ticker: token.into(),
            debit: amount,
            credit: 0,
            trade_id: None,
            business_code: None,
        }
    }

    pub fn credit(
        account: LedgerAccount,
        owner: Option<Uuid>,
        token: impl Into<String>,
        amount: u128,
    ) -> Self {
        Self {
            account,
            owner_account_id: owner,
            token_ticker: token.into(),
            debit: 0,
            credit: amount,
            trade_id: None,
            business_code: None,
        }
    }

    pub fn with_trade(mut self, trade_id: Uuid) -> Self {
        self.trade_id = Some(trade_id);
        self
    }

    pub fn with_code(mut self, business_code: &'static str) -> Self {
        self.business_code = Some(business_code);
        self
    }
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
            if line.debit == 0 && line.credit == 0 {
                continue;
            }
            if line.debit > 0 && line.credit > 0 {
                return Err(ExchangeError::InvalidParameter {
                    message: "ledger line has both sides".to_string(),
                });
            }
            if line.account.is_client() != line.owner_account_id.is_some() {
                return Err(ExchangeError::InvalidParameter {
                    message: "ledger owner does not match the account".to_string(),
                });
            }
            sqlx::query(
                r#"
                INSERT INTO ledger_entries (
                    venue_id, tx_id, account, owner_account_id, token_ticker,
                    debit, credit, business_code, command_id, trade_id
                )
                VALUES ($1, $2, $3::ledger_account, $4, $5, $6::numeric, $7::numeric, $8, $9, $10)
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
            .execute(&mut **tx)
            .await?;

            if line.account.is_client() {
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
        let account_id = line.owner_account_id.ok_or_else(|| ExchangeError::InvalidParameter {
            message: "client ledger line has no owner".to_string(),
        })?;
        let now = Utc::now();
        let available_debit = if matches!(line.account, LedgerAccount::ClientAvailable) {
            line.debit
        } else {
            0
        };
        let available_credit = if matches!(line.account, LedgerAccount::ClientAvailable) {
            line.credit
        } else {
            0
        };
        let locked_debit = if matches!(line.account, LedgerAccount::ClientLocked) {
            line.debit
        } else {
            0
        };
        let locked_credit = if matches!(line.account, LedgerAccount::ClientLocked) {
            line.credit
        } else {
            0
        };

        if available_debit > 0 || locked_debit > 0 {
            let updated = sqlx::query(
                r#"
                UPDATE balance_projections
                SET available = available - $3::numeric,
                    locked = locked - $4::numeric,
                    updated_at = $5
                WHERE account_id = $1
                  AND token_ticker = $2
                  AND available >= $3::numeric
                  AND locked >= $4::numeric
                "#,
            )
            .bind(account_id)
            .bind(&line.token_ticker)
            .bind(available_debit.to_string())
            .bind(locked_debit.to_string())
            .bind(now)
            .execute(&mut **tx)
            .await?;
            if updated.rows_affected() == 0 {
                let required = available_debit.max(locked_debit);
                return Err(ExchangeError::InsufficientBalance {
                    token_ticker: line.token_ticker.clone(),
                    required,
                });
            }
        }

        if available_credit > 0 || locked_credit > 0 {
            sqlx::query(
                r#"
                INSERT INTO balance_projections (account_id, token_ticker, available, locked, updated_at)
                VALUES ($1, $2, $3::numeric, $4::numeric, $5)
                ON CONFLICT (account_id, token_ticker) DO UPDATE SET
                    available = balance_projections.available + EXCLUDED.available,
                    locked = balance_projections.locked + EXCLUDED.locked,
                    updated_at = EXCLUDED.updated_at
                "#,
            )
            .bind(account_id)
            .bind(&line.token_ticker)
            .bind(available_credit.to_string())
            .bind(locked_credit.to_string())
            .bind(now)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    /// Opening balance for the test faucet and for test setup. Writes a balanced pair.
    pub async fn credit_opening(
        &self,
        account_id: Uuid,
        token_ticker: &str,
        amount: u128,
    ) -> Result<Balance> {
        self.get_token(token_ticker).await.map_err(|_| ExchangeError::TokenNotFound {
            ticker: token_ticker.to_string(),
        })?;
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
