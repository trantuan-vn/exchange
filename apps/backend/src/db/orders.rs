use chrono::Utc;
use sqlx::Row;
use uuid::Uuid;

use crate::db::{Db, Postgres, Transaction};
use crate::errors::Result;
use crate::models::domain::{CommandOrigin, Order, OrderStatus, OrderType, Side};
use crate::utils::BigDecimalExt;
use bigdecimal::BigDecimal;

const ORDER_COLUMNS: &str = "id, account_id, command_id, market_id, price, size, side::TEXT as side, type::TEXT as order_type, status::TEXT as status, filled_size, created_at, updated_at";

fn order_from_row(row: &sqlx::postgres::PgRow) -> Order {
    let price: BigDecimal = row.get("price");
    let size: BigDecimal = row.get("size");
    let filled_size: BigDecimal = row.get("filled_size");
    let side_str: String = row.get("side");
    let type_str: String = row.get("order_type");
    let status_str: String = row.get("status");
    let price = price.to_u128();
    Order {
        id: row.get("id"),
        account_id: row.get("account_id"),
        command_id: row.get("command_id"),
        market_id: row.get("market_id"),
        price,
        size: size.to_u128(),
        side: side_str.parse().unwrap_or(Side::Buy),
        order_type: type_str.parse().unwrap_or(OrderType::Limit),
        status: status_str.parse().unwrap_or(OrderStatus::Pending),
        filled_size: filled_size.to_u128(),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        quote_locked: 0,
        lock_price: price,
        match_keys: Vec::new(),
    }
}

impl Db {
    pub async fn insert_order_tx(
        tx: &mut Transaction<'_, Postgres>,
        order: &Order,
        origin: &CommandOrigin,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO orders (
                id, account_id, command_id, market_id, price, size, side, type, status,
                filled_size, created_at, updated_at, device_id, client_ip, source
            )
            VALUES (
                $1, $2, $3, $4, $5::numeric, $6::numeric, $7::side, $8::order_type, $9::order_status,
                $10::numeric, $11, $12, $13, $14, $15
            )
            "#,
        )
        .bind(order.id)
        .bind(order.account_id)
        .bind(order.command_id)
        .bind(&order.market_id)
        .bind(order.price.to_string())
        .bind(order.size.to_string())
        .bind(order.side.to_string())
        .bind(order.order_type.to_string())
        .bind(order.status.to_string())
        .bind(order.filled_size.to_string())
        .bind(order.created_at)
        .bind(order.updated_at)
        .bind(origin.device_id)
        .bind(origin.ip.as_deref())
        .bind(origin.source.map(|source| source.as_str()))
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn update_order_fill_tx(
        tx: &mut Transaction<'_, Postgres>,
        order_id: Uuid,
        filled_size: u128,
        status: OrderStatus,
    ) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE orders
            SET filled_size = $1::numeric, status = $2::order_status, updated_at = $3
            WHERE id = $4
            "#,
        )
        .bind(filled_size.to_string())
        .bind(status.to_string())
        .bind(Utc::now())
        .bind(order_id)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn find_order(&self, order_id: Uuid) -> Result<Option<Order>> {
        let row = sqlx::query(&format!("SELECT {ORDER_COLUMNS} FROM orders WHERE id = $1"))
            .bind(order_id)
            .fetch_optional(&self.postgres)
            .await?;
        Ok(row.as_ref().map(order_from_row))
    }

    pub async fn list_open_orders(&self) -> Result<Vec<Order>> {
        let rows = sqlx::query(
            r#"
            SELECT o.id, o.account_id, o.command_id, o.market_id, o.price, o.size,
                   o.side::TEXT as side, o.type::TEXT as order_type, o.status::TEXT as status,
                   o.filled_size, o.created_at, o.updated_at
            FROM orders o
            JOIN accounts a ON a.id = o.account_id
            WHERE a.venue_id = $1
              AND o.status IN ('pending', 'partially_filled')
            ORDER BY o.created_at ASC, o.id ASC
            "#,
        )
        .bind(crate::venue::id())
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows.iter().map(order_from_row).collect())
    }

    pub async fn list_orders_for_account(
        &self,
        account_id: Uuid,
        market_id: Option<&str>,
        status: Option<OrderStatus>,
        limit: u32,
    ) -> Result<Vec<Order>> {
        let limit_i = std::cmp::min(limit, 1000) as i64;
        let wants_open = matches!(
            status,
            None | Some(OrderStatus::Pending) | Some(OrderStatus::PartiallyFilled)
        );
        let wants_history = !matches!(
            status,
            Some(OrderStatus::Pending) | Some(OrderStatus::PartiallyFilled)
        );
        let mut orders = Vec::new();
        if wants_open {
            orders.extend(
                self.open_orders_for_account(account_id, market_id, status, limit_i)
                    .await?,
            );
        }
        if wants_history {
            orders.extend(
                self.order_history_for_account(account_id, market_id, status, limit_i)
                    .await?,
            );
        }
        orders.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then(right.id.cmp(&left.id))
        });
        orders.truncate(limit_i as usize);
        Ok(orders)
    }

    async fn open_orders_for_account(
        &self,
        account_id: Uuid,
        market_id: Option<&str>,
        status: Option<OrderStatus>,
        limit: i64,
    ) -> Result<Vec<Order>> {
        let status = match status {
            Some(OrderStatus::Pending) => Some("pending"),
            Some(OrderStatus::PartiallyFilled) => Some("partially_filled"),
            _ => None,
        };
        let rows = sqlx::query(
            r#"
            SELECT id, account_id, command_id, market_id, price, size,
                   side::TEXT as side, type::TEXT as order_type, status::TEXT as status,
                   filled_size, created_at, updated_at
            FROM orders
            WHERE account_id = $1
              AND ($2::text IS NULL OR market_id = $2)
              AND (
                    ($3::text IS NULL AND status IN ('pending', 'partially_filled'))
                    OR status = $3::order_status
                  )
              AND current_user <> 'replica_reader'
            ORDER BY created_at DESC
            LIMIT $4
            "#,
        )
        .bind(account_id)
        .bind(market_id)
        .bind(status)
        .bind(limit)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows.iter().map(order_from_row).collect())
    }

    async fn order_history_for_account(
        &self,
        account_id: Uuid,
        market_id: Option<&str>,
        status: Option<OrderStatus>,
        limit: i64,
    ) -> Result<Vec<Order>> {
        let status = match status {
            Some(OrderStatus::Filled) => Some("filled"),
            Some(OrderStatus::Cancelled) => Some("cancelled"),
            _ => None,
        };
        let rows = sqlx::query(
            r#"
            SELECT id, account_id, command_id, market_id, price, size,
                   side::TEXT as side, type::TEXT as order_type, status::TEXT as status,
                   filled_size, created_at, updated_at
            FROM (
                SELECT id, account_id, command_id, market_id, price, size, side, type, status,
                       filled_size, created_at, updated_at
                FROM orders
                WHERE account_id = $1
                  AND ($2::text IS NULL OR market_id = $2)
                  AND ($3::text IS NULL OR status = $3::order_status)
                  AND status NOT IN ('pending', 'partially_filled')
                  AND created_at >= (CURRENT_TIMESTAMP - INTERVAL '10 years')
                  AND created_at < (CURRENT_TIMESTAMP + INTERVAL '2 seconds')
                UNION ALL
                SELECT id, account_id, command_id, market_id, price, size, side, type, status,
                       filled_size, created_at, updated_at
                FROM archive.orders
                WHERE account_id = $1
                  AND ($2::text IS NULL OR market_id = $2)
                  AND ($3::text IS NULL OR status = $3::order_status)
                  AND status NOT IN ('pending', 'partially_filled')
                  AND created_at >= (CURRENT_TIMESTAMP - INTERVAL '10 years')
                  AND created_at < (CURRENT_TIMESTAMP + INTERVAL '2 seconds')
            ) history
            WHERE current_user = 'replica_reader'
            ORDER BY created_at DESC
            LIMIT $4
            "#,
        )
        .bind(account_id)
        .bind(market_id)
        .bind(status)
        .bind(limit)
        .fetch_all(&self.replica)
        .await?;
        Ok(rows.iter().map(order_from_row).collect())
    }

    pub async fn buy_fill_sizes(
        &self,
        order_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Vec<u128>>> {
        let rows = sqlx::query(
            r#"
            SELECT buyer_order_id, size::TEXT as size
            FROM trades
            WHERE buyer_order_id = ANY($1)
            ORDER BY timestamp ASC, id ASC
            "#,
        )
        .bind(order_ids)
        .fetch_all(&self.postgres)
        .await?;
        let mut sizes = std::collections::HashMap::<Uuid, Vec<u128>>::new();
        for row in rows {
            let id: Uuid = row.get("buyer_order_id");
            let size: String = row.get("size");
            sizes.entry(id).or_default().push(size.parse().unwrap_or(0));
        }
        Ok(sizes)
    }
}
