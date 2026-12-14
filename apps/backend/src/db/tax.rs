use chrono::{DateTime, Utc};
use sqlx::Row;
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::{ExchangeError, Result};
use crate::ledger::money::{self, Disposal, OpenLot, Rounding, Withholding};
use crate::models::domain::PartyKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxParameter {
    pub id: Uuid,
    pub venue_id: String,
    pub withholding_bps: i32,
    pub rounding: Rounding,
    pub effective_at: DateTime<Utc>,
}

impl TaxParameter {
    pub fn withholding(&self) -> Withholding {
        Withholding {
            bps: self.withholding_bps,
            rounding: self.rounding,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TaxWithholding {
    pub venue_id: String,
    pub trade_id: Uuid,
    pub seller_account_id: Uuid,
    pub quote_amount: u128,
    pub tax_amount: u128,
    pub withholding_bps: i32,
    pub rounding: Rounding,
    pub parameter_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementRole {
    Buyer,
    Seller,
}

impl StatementRole {
    pub fn as_str(self) -> &'static str {
        match self {
            StatementRole::Buyer => "buyer",
            StatementRole::Seller => "seller",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StatementLine {
    pub account_id: Uuid,
    pub trade_id: Uuid,
    pub role: StatementRole,
    pub quote_amount: u128,
    pub fee_amount: u128,
    pub vat_amount: u128,
    pub tax_amount: u128,
    pub fee_schedule_id: Option<Uuid>,
}

fn numeric(row: &sqlx::postgres::PgRow, column: &str) -> Result<u128> {
    row.get::<String, _>(column)
        .parse()
        .map_err(|_| ExchangeError::InvalidParameter {
            message: format!("{column} is not a u128"),
        })
}

fn optional_numeric(row: &sqlx::postgres::PgRow, column: &str) -> Result<Option<u128>> {
    row.get::<Option<String>, _>(column)
        .map(|value| {
            value.parse().map_err(|_| ExchangeError::InvalidParameter {
                message: format!("{column} is not a u128"),
            })
        })
        .transpose()
}

impl Db {
    /// Row with the latest `effective_at <= at` for the venue.
    pub async fn effective_tax_parameter(
        &self,
        venue_id: &str,
        at: DateTime<Utc>,
    ) -> Result<Option<TaxParameter>> {
        let row = sqlx::query(
            r#"
            SELECT id, venue_id, withholding_bps, rounding, effective_at
            FROM tax_parameters
            WHERE venue_id = $1 AND effective_at <= $2
            ORDER BY effective_at DESC
            LIMIT 1
            "#,
        )
        .bind(venue_id)
        .bind(at)
        .fetch_optional(&self.postgres)
        .await?;
        row.map(|row| -> Result<TaxParameter> {
            let rounding: String = row.get("rounding");
            Ok(TaxParameter {
                id: row.get("id"),
                venue_id: row.get("venue_id"),
                withholding_bps: row.get("withholding_bps"),
                rounding: rounding
                    .parse()
                    .map_err(|message| ExchangeError::InvalidParameter { message })?,
                effective_at: row.get("effective_at"),
            })
        })
        .transpose()
    }

    /// `parties.kind` through `accounts.party_id`. `None` for a party-less `internal` account.
    pub async fn party_kind_of(&self, account_id: Uuid) -> Result<Option<PartyKind>> {
        let kind: Option<String> = sqlx::query_scalar(
            r#"
            SELECT p.kind::TEXT
            FROM accounts a
            JOIN parties p ON p.id = a.party_id
            WHERE a.id = $1
            "#,
        )
        .bind(account_id)
        .fetch_optional(&self.postgres)
        .await?;
        kind.map(|kind| {
            kind.parse()
                .map_err(|message| ExchangeError::InvalidParameter { message })
        })
        .transpose()
    }

    pub async fn insert_tax_withholding_tx(
        tx: &mut Transaction<'_, Postgres>,
        row: &TaxWithholding,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO tax_withholdings (
                venue_id, trade_id, seller_account_id, quote_amount, tax_amount,
                withholding_bps, rounding, parameter_id
            )
            VALUES ($1, $2, $3, $4::numeric, $5::numeric, $6, $7, $8)
            "#,
        )
        .bind(&row.venue_id)
        .bind(row.trade_id)
        .bind(row.seller_account_id)
        .bind(row.quote_amount.to_string())
        .bind(row.tax_amount.to_string())
        .bind(row.withholding_bps)
        .bind(row.rounding.as_str())
        .bind(row.parameter_id)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn insert_statement_line_tx(
        tx: &mut Transaction<'_, Postgres>,
        line: &StatementLine,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO statement_lines (
                account_id, trade_id, role, quote_amount, fee_amount, vat_amount, tax_amount, fee_schedule_id
            )
            VALUES ($1, $2, $3, $4::numeric, $5::numeric, $6::numeric, $7::numeric, $8)
            "#,
        )
        .bind(line.account_id)
        .bind(line.trade_id)
        .bind(line.role.as_str())
        .bind(line.quote_amount.to_string())
        .bind(line.fee_amount.to_string())
        .bind(line.vat_amount.to_string())
        .bind(line.tax_amount.to_string())
        .bind(line.fee_schedule_id)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn list_statement_lines(
        &self,
        account_id: Uuid,
        limit: u32,
    ) -> Result<Vec<crate::models::api::ApiStatementLine>> {
        use sqlx::Row;
        let limit = std::cmp::min(limit, 1000) as i64;
        let rows = sqlx::query(
            r#"
            SELECT trade_id, role, quote_amount::TEXT, fee_amount::TEXT, vat_amount::TEXT,
                   tax_amount::TEXT, fee_schedule_id, created_at
            FROM (
                SELECT id, trade_id, role, quote_amount, fee_amount, vat_amount, tax_amount,
                       fee_schedule_id, created_at
                FROM statement_lines
                WHERE account_id = $1
                  AND created_at >= (CURRENT_TIMESTAMP - INTERVAL '10 years')
                  AND created_at < (CURRENT_TIMESTAMP + INTERVAL '2 seconds')
                UNION ALL
                SELECT id, trade_id, role, quote_amount, fee_amount, vat_amount, tax_amount,
                       fee_schedule_id, created_at
                FROM archive.statement_lines
                WHERE account_id = $1
                  AND created_at >= (CURRENT_TIMESTAMP - INTERVAL '10 years')
                  AND created_at < (CURRENT_TIMESTAMP + INTERVAL '2 seconds')
            ) history
            WHERE current_user = 'replica_reader'
            ORDER BY created_at DESC, id DESC
            LIMIT $2
            "#,
        )
        .bind(account_id)
        .bind(limit)
        .fetch_all(&self.replica)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| crate::models::api::ApiStatementLine {
                trade_id: row.get::<Uuid, _>("trade_id").to_string(),
                role: row.get("role"),
                quote_amount: row.get("quote_amount"),
                fee_amount: row.get("fee_amount"),
                vat_amount: row.get("vat_amount"),
                tax_amount: row.get("tax_amount"),
                fee_schedule_id: row
                    .get::<Option<Uuid>, _>("fee_schedule_id")
                    .map(|id| id.to_string()),
                created_at: row.get("created_at"),
            })
            .collect())
    }

    /// Lot opened by a `vn_organization` buy. No lot when `size` is zero.
    pub async fn open_tax_lot_tx(
        tx: &mut Transaction<'_, Postgres>,
        account_id: Uuid,
        token_ticker: &str,
        trade_id: Uuid,
        size: u128,
        cost_quote: u128,
    ) -> Result<Option<Uuid>> {
        if size == 0 {
            return Ok(None);
        }
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO tax_lots (
                account_id, token_ticker, opened_by_trade_id,
                original_size, original_cost_quote, size_remaining, cost_remaining
            )
            VALUES ($1, $2, $3, $4::numeric, $5::numeric, $4::numeric, $5::numeric)
            RETURNING id
            "#,
        )
        .bind(account_id)
        .bind(token_ticker)
        .bind(trade_id)
        .bind(size.to_string())
        .bind(cost_quote.to_string())
        .fetch_one(&mut **tx)
        .await?;
        Ok(Some(id))
    }

    /// Lot opened by a credited deposit of a `vn_organization` account. Cost stays unknown; a
    /// later sale against it records a disposal with `cost_quote` NULL (spec C 5.6).
    pub async fn open_deposit_lot_tx(
        tx: &mut Transaction<'_, Postgres>,
        account_id: Uuid,
        token_ticker: &str,
        chain_transfer_id: Uuid,
        size: u128,
    ) -> Result<Option<Uuid>> {
        if size == 0 {
            return Ok(None);
        }
        let id: Option<Uuid> = sqlx::query_scalar(
            r#"
            INSERT INTO tax_lots (
                account_id, token_ticker, source, opened_by_deposit_id,
                original_size, original_cost_quote, size_remaining, cost_remaining
            )
            VALUES ($1, $2, 'deposit', $3, $4::numeric, NULL, $4::numeric, NULL)
            ON CONFLICT (opened_by_deposit_id) DO NOTHING
            RETURNING id
            "#,
        )
        .bind(account_id)
        .bind(token_ticker)
        .bind(chain_transfer_id)
        .bind(size.to_string())
        .fetch_optional(&mut **tx)
        .await?;
        Ok(id)
    }

    /// Lots with size left, oldest first, locked for this transaction.
    pub async fn open_tax_lots_tx(
        tx: &mut Transaction<'_, Postgres>,
        account_id: Uuid,
        token_ticker: &str,
    ) -> Result<Vec<OpenLot>> {
        let rows = sqlx::query(
            r#"
            SELECT id, size_remaining::TEXT AS size_remaining, cost_remaining::TEXT AS cost_remaining
            FROM tax_lots
            WHERE account_id = $1 AND token_ticker = $2 AND size_remaining > 0
            ORDER BY created_at, id
            FOR UPDATE
            "#,
        )
        .bind(account_id)
        .bind(token_ticker)
        .fetch_all(&mut **tx)
        .await?;
        rows.iter()
            .map(|row| -> Result<OpenLot> {
                Ok(OpenLot {
                    id: row.get("id"),
                    size_remaining: numeric(row, "size_remaining")?,
                    cost_remaining: optional_numeric(row, "cost_remaining")?,
                })
            })
            .collect()
    }

    pub async fn insert_tax_lot_disposal_tx(
        tx: &mut Transaction<'_, Postgres>,
        trade_id: Uuid,
        account_id: Uuid,
        disposal: &Disposal,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO tax_lot_disposals (trade_id, account_id, open_lot_id, size, cost_quote, proceeds_quote)
            VALUES ($1, $2, $3, $4::numeric, $5::numeric, $6::numeric)
            "#,
        )
        .bind(trade_id)
        .bind(account_id)
        .bind(disposal.lot_id)
        .bind(disposal.size.to_string())
        .bind(disposal.cost_quote.map(|cost| cost.to_string()))
        .bind(disposal.proceeds_quote.to_string())
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    /// FIFO disposal of a `vn_organization` sale slice: draws lots down and records each part.
    pub async fn dispose_tax_lots_tx(
        tx: &mut Transaction<'_, Postgres>,
        account_id: Uuid,
        token_ticker: &str,
        trade_id: Uuid,
        fill_size: u128,
        proceeds: u128,
    ) -> Result<Vec<Disposal>> {
        let lots = Self::open_tax_lots_tx(tx, account_id, token_ticker).await?;
        let disposals = money::allocate_disposals(&lots, fill_size, proceeds)?;
        for disposal in &disposals {
            if let Some(lot_id) = disposal.lot_id {
                sqlx::query(
                    r#"
                    UPDATE tax_lots
                    SET size_remaining = size_remaining - $2::numeric,
                        cost_remaining = cost_remaining - $3::numeric
                    WHERE id = $1
                    "#,
                )
                .bind(lot_id)
                .bind(disposal.size.to_string())
                .bind(disposal.cost_quote.map(|cost| cost.to_string()))
                .execute(&mut **tx)
                .await?;
            }
            Self::insert_tax_lot_disposal_tx(tx, trade_id, account_id, disposal).await?;
        }
        Ok(disposals)
    }
}
