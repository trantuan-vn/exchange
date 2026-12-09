use sqlx::Row;
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::Result;
use crate::models::domain::{Side, Trade};

fn trade_from_row(row: &sqlx::postgres::PgRow) -> Trade {
    let side_str: String = row.get("side");
    Trade {
        id: row.get("id"),
        market_id: row.get("market_id"),
        buyer_account_id: row.get("buyer_account_id"),
        seller_account_id: row.get("seller_account_id"),
        buyer_order_id: row.get("buyer_order_id"),
        seller_order_id: row.get("seller_order_id"),
        price: row.get::<String, _>("price").parse().unwrap_or(0),
        size: row.get::<String, _>("size").parse().unwrap_or(0),
        quote_amount: row.get::<String, _>("quote_amount").parse().unwrap_or(0),
        buyer_fee: row.get::<String, _>("buyer_fee").parse().unwrap_or(0),
        seller_fee: row.get::<String, _>("seller_fee").parse().unwrap_or(0),
        maker_fee_bps_applied: row.get("maker_fee_bps_applied"),
        taker_fee_bps_applied: row.get("taker_fee_bps_applied"),
        side: if side_str == "buy" {
            Side::Buy
        } else {
            Side::Sell
        },
        timestamp: row.get("timestamp"),
        fee_schedule_id: row.get("fee_schedule_id"),
        buyer_vat: row.get::<String, _>("buyer_vat").parse().unwrap_or(0),
        seller_vat: row.get::<String, _>("seller_vat").parse().unwrap_or(0),
        tax_amount: row.get::<String, _>("tax_amount").parse().unwrap_or(0),
        tax_parameter_id: row.get("tax_parameter_id"),
    }
}

const TRADE_SELECT: &str = r#"
    id, market_id, buyer_account_id, seller_account_id, buyer_order_id, seller_order_id,
    price::TEXT as price, size::TEXT as size, quote_amount::TEXT as quote_amount,
    buyer_fee::TEXT as buyer_fee, seller_fee::TEXT as seller_fee,
    maker_fee_bps_applied, taker_fee_bps_applied, side::TEXT as side, timestamp,
    fee_schedule_id, buyer_vat::TEXT as buyer_vat, seller_vat::TEXT as seller_vat,
    tax_amount::TEXT as tax_amount, tax_parameter_id
"#;

impl Db {
    pub async fn insert_trade_tx(tx: &mut Transaction<'_, Postgres>, trade: &Trade) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO trades (
                id, market_id, buyer_account_id, seller_account_id, buyer_order_id, seller_order_id,
                price, size, side, timestamp, quote_amount, buyer_fee, seller_fee,
                maker_fee_bps_applied, taker_fee_bps_applied,
                fee_schedule_id, buyer_vat, seller_vat, tax_amount, tax_parameter_id
            )
            VALUES (
                $1, $2, $3, $4, $5, $6, $7::numeric, $8::numeric, $9::side, $10,
                $11::numeric, $12::numeric, $13::numeric, $14, $15,
                $16, $17::numeric, $18::numeric, $19::numeric, $20
            )
            "#,
        )
        .bind(trade.id)
        .bind(&trade.market_id)
        .bind(trade.buyer_account_id)
        .bind(trade.seller_account_id)
        .bind(trade.buyer_order_id)
        .bind(trade.seller_order_id)
        .bind(trade.price.to_string())
        .bind(trade.size.to_string())
        .bind(trade.side.to_string())
        .bind(trade.timestamp)
        .bind(trade.quote_amount.to_string())
        .bind(trade.buyer_fee.to_string())
        .bind(trade.seller_fee.to_string())
        .bind(trade.maker_fee_bps_applied)
        .bind(trade.taker_fee_bps_applied)
        .bind(trade.fee_schedule_id)
        .bind(trade.buyer_vat.to_string())
        .bind(trade.seller_vat.to_string())
        .bind(trade.tax_amount.to_string())
        .bind(trade.tax_parameter_id)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn list_trades_for_account(
        &self,
        account_id: Uuid,
        market_id: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Trade>> {
        let limit = std::cmp::min(limit, 1000) as i64;
        let rows = sqlx::query(&format!(
            r#"
            SELECT {TRADE_SELECT}
            FROM trades
            WHERE (buyer_account_id = $1 OR seller_account_id = $1)
              AND ($2::text IS NULL OR market_id = $2)
            ORDER BY timestamp DESC
            LIMIT $3
            "#
        ))
        .bind(account_id)
        .bind(market_id)
        .bind(limit)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows.iter().map(trade_from_row).collect())
    }
}
