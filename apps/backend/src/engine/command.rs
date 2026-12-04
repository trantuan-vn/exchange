use std::collections::HashSet;

use chrono::Utc;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db::events::StoredOutcome;
use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::engine::matcher::Matcher;
use crate::engine::math::{buy_cap, buy_slice_release, fee_on, quote_amount, sell_cap};
use crate::errors::ExchangeError;
use crate::fault;
use crate::models::api::{OrderCancelled, OrderPlaced, OrdersCancelled};
use crate::models::domain::{
    CommandBody, EngineEvent, EngineReply, Market, Order, OrderStatus, OrderType, Side, Trade,
};

use super::MatchingEngine;

#[derive(Clone, Copy)]
pub(super) enum Observe {
    Committed,
    Rejected,
}

impl MatchingEngine {
    pub(super) async fn handle_place(
        &mut self,
        command: crate::models::domain::PlaceCommand,
        already_received: bool,
    ) -> Option<Observe> {
        let crate::models::domain::PlaceCommand {
            command_id,
            account_id,
            order_id,
            market_id,
            side,
            order_type,
            price,
            size,
            request,
            ip,
            response_tx,
        } = command;

        if let Some(outcome) = self.known_outcome(command_id, account_id, &request).await {
            return finish_place(response_tx, outcome);
        }

        let market = match self.db.get_market(&market_id).await {
            Ok(market) => market,
            Err(error) => return self.pre_journal(already_received, command_id, account_id, Some(&market_id), "place", &request, ip.as_deref(), response_tx, error).await,
        };
        let base = match self.db.get_token(&market.base_ticker).await {
            Ok(token) => token,
            Err(error) => return self.pre_journal(already_received, command_id, account_id, Some(&market_id), "place", &request, ip.as_deref(), response_tx, error).await,
        };

        if let Err(error) = validate_order(order_type, price, size, &market) {
            return self.pre_journal(already_received, command_id, account_id, Some(&market_id), "place", &request, ip.as_deref(), response_tx, error).await;
        }
        if let Err(error) = self.cap_overflow(order_type, side, &market).await {
            return self.pre_journal(already_received, command_id, account_id, Some(&market_id), "place", &request, ip.as_deref(), response_tx, error).await;
        }

        if !already_received {
            if let Err(error) = self.db.insert_received(command_id, account_id, Some(&market_id), "place", &request, ip.as_deref()).await {
                reply(response_tx, Err(error));
                return None;
            }
            fault::check("after_received");
        }

        let plan = match self.plan_place(order_id, command_id, account_id, &market, base.decimals, side, order_type, price, size).await {
            Ok(plan) => plan,
            Err(error) => return self.reject_place(command_id, account_id, &market_id, &request, ip.as_deref(), response_tx, error).await,
        };

        let tx_id = Uuid::new_v4();
        let mut tx = match self.db.begin_transaction().await {
            Ok(tx) => tx,
            Err(error) => {
                reply(response_tx, Err(error));
                return None;
            }
        };
        let commit = async {
            self.db.post_ledger(&mut tx, tx_id, command_id, "place", &plan.lines).await?;
            crate::db::Db::insert_order_tx(&mut tx, &plan.order).await?;
            for fill in &plan.fills {
                crate::db::Db::update_order_fill_tx(&mut tx, fill.maker_id, fill.maker_filled, fill.maker_status).await?;
                crate::db::Db::insert_trade_tx(&mut tx, &fill.trade).await?;
            }
            let body = serde_json::to_value(OrderPlaced {
                order: plan.order.clone().into(),
                trades: plan.fills.iter().map(|fill| fill.trade.clone().into()).collect(),
            }).unwrap_or(Value::Null);
            crate::db::Db::insert_terminal(&mut tx, command_id, account_id, Some(&market_id), "place", "committed", &request, 200, &body, ip.as_deref()).await?;
            tx.commit().await?;
            Ok::<_, ExchangeError>(())
        }.await;

        if let Err(error) = commit {
            if is_business_rejection(&error) {
                return self.reject_place(command_id, account_id, &market_id, &request, ip.as_deref(), response_tx, error).await;
            }
            reply(response_tx, Err(error));
            return None;
        }

        fault::check("after_commit");
        {
            let mut books = self.orderbooks.write().await;
            let book = books.get_or_create(&plan.order.market_id);
            for fill in &plan.fills {
                book.apply_maker_fill(fill.maker_id, fill.maker_fill, fill.maker_quote_locked);
            }
            if plan.rest {
                book.add_order(plan.order.clone());
            }
        }
        self.broadcast_place(&plan).await;
        let clickhouse = self.db.clone();
        let trades: Vec<Trade> = plan.fills.iter().map(|fill| fill.trade.clone()).collect();
        tokio::spawn(async move {
            for trade in trades {
                if let Err(error) = clickhouse.insert_trade_to_clickhouse(&trade).await {
                    log::warn!("clickhouse trade insert failed: {error}");
                }
            }
        });
        self.fail_on_invariant().await;
        let placed = OrderPlaced {
            order: plan.order.into(),
            trades: plan.fills.into_iter().map(|fill| fill.trade.into()).collect(),
        };
        reply(response_tx, Ok(placed));
        Some(Observe::Committed)
    }

    pub(super) async fn handle_cancel(
        &mut self,
        command: crate::models::domain::CancelCommand,
        already_received: bool,
    ) -> Option<Observe> {
        let crate::models::domain::CancelCommand {
            command_id,
            account_id,
            order_id,
            request,
            ip,
            response_tx,
        } = command;
        if let Some(outcome) = self.known_outcome(command_id, account_id, &request).await {
            return finish_cancel(response_tx, outcome);
        }
        if !already_received {
            if let Err(error) = self.db.insert_received(command_id, account_id, None, "cancel", &request, ip.as_deref()).await {
                reply(response_tx, Err(error));
                return None;
            }
            fault::check("after_received");
        }
        let order = match self.open_order_for_cancel(order_id, account_id).await {
            Ok(order) => order,
            Err(error) => return self.reject_cancel(command_id, account_id, None, &request, ip.as_deref(), response_tx, error).await,
        };
        let market = match self.db.get_market(&order.market_id).await {
            Ok(market) => market,
            Err(error) => return self.reject_cancel(command_id, account_id, Some(&order.market_id), &request, ip.as_deref(), response_tx, error).await,
        };
        let (token, amount) = unlock_of(&order, &market);
        let mut lines = Vec::new();
        push_unlock(&mut lines, account_id, &token, amount);
        if let Err(error) = self.commit_cancel_like(command_id, account_id, Some(&order.market_id), "cancel", &request, ip.as_deref(), &lines, &[(order.id, order.filled_size, OrderStatus::Cancelled)], &[]).await {
            if is_business_rejection(&error) {
                return self.reject_cancel(command_id, account_id, Some(&order.market_id), &request, ip.as_deref(), response_tx, error).await;
            }
            reply(response_tx, Err(error));
            return None;
        }
        fault::check("after_commit");
        {
            let mut books = self.orderbooks.write().await;
            let _ = books.cancel_order(order.id, account_id);
        }
        let _ = self.event_tx.send(EngineEvent::OrderCancelled { order_id: order.id, account_id });
        self.broadcast_balances([(account_id, token)].into_iter()).await;
        self.fail_on_invariant().await;
        reply(response_tx, Ok(OrderCancelled { order_id: order.id.to_string() }));
        Some(Observe::Committed)
    }

    pub(super) async fn handle_cancel_all(
        &mut self,
        command: crate::models::domain::CancelAllCommand,
        already_received: bool,
    ) -> Option<Observe> {
        let crate::models::domain::CancelAllCommand {
            command_id,
            account_id,
            market_id,
            request,
            ip,
            response_tx,
        } = command;
        if let Some(outcome) = self.known_outcome(command_id, account_id, &request).await {
            return finish_cancel_all(response_tx, outcome);
        }
        if !already_received {
            if let Err(error) = self.db.insert_received(command_id, account_id, market_id.as_deref(), "cancel_all", &request, ip.as_deref()).await {
                reply(response_tx, Err(error));
                return None;
            }
            fault::check("after_received");
        }
        let orders = {
            let books = self.orderbooks.read().await;
            let mut found = Vec::new();
            for (id, book) in books.iter() {
                if market_id.as_ref().is_some_and(|market| market != id.as_str()) {
                    continue;
                }
                for side in [Side::Buy, Side::Sell] {
                    let levels = match side {
                        Side::Buy => &book.bids,
                        Side::Sell => &book.asks,
                    };
                    for queue in levels.values() {
                        for order in queue {
                            if order.account_id == account_id {
                                found.push(order.clone());
                            }
                        }
                    }
                }
            }
            found
        };
        for order in &orders {
            if self.open_order_for_cancel(order.id, account_id).await.is_err() {
                log::error!("cancel-all saw a book order that is not an open database order");
                std::process::exit(1);
            }
        }
        let mut lines = Vec::new();
        let mut updates = Vec::new();
        let mut affected = HashSet::new();
        let mut ids = Vec::new();
        for order in &orders {
            let market = match self.db.get_market(&order.market_id).await {
                Ok(market) => market,
                Err(error) => {
                    reply(response_tx, Err(error));
                    return None;
                }
            };
            let (token, amount) = unlock_of(order, &market);
            push_unlock(&mut lines, account_id, &token, amount);
            if amount > 0 {
                affected.insert((account_id, token));
            }
            updates.push((order.id, order.filled_size, OrderStatus::Cancelled));
            ids.push(order.id.to_string());
        }
        if let Err(error) = self.commit_cancel_like(command_id, account_id, market_id.as_deref(), "cancel_all", &request, ip.as_deref(), &lines, &updates, &[]).await {
            if is_business_rejection(&error) {
                return self.reject_cancel_all(command_id, account_id, market_id.as_deref(), &request, ip.as_deref(), response_tx, error).await;
            }
            reply(response_tx, Err(error));
            return None;
        }
        fault::check("after_commit");
        {
            let mut books = self.orderbooks.write().await;
            let _ = books.cancel_all_orders(account_id, market_id.as_deref());
        }
        for order in &orders {
            let _ = self.event_tx.send(EngineEvent::OrderCancelled { order_id: order.id, account_id });
        }
        self.broadcast_balances(affected.into_iter()).await;
        self.fail_on_invariant().await;
        let count = ids.len();
        reply(response_tx, Ok(OrdersCancelled { cancelled_order_ids: ids, count }));
        Some(Observe::Committed)
    }

    async fn known_outcome(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        request: &CommandBody,
    ) -> Option<Result<StoredOutcome, ExchangeError>> {
        match self.db.load_command(command_id).await {
            Ok(None) => None,
            Ok(Some(stored)) => {
                if stored.account_id != account_id || &stored.request != request {
                    Some(Err(ExchangeError::CommandConflict))
                } else if let Some(outcome) = stored.outcome {
                    Some(Ok(outcome))
                } else {
                    None
                }
            }
            Err(error) => Some(Err(error)),
        }
    }

    async fn cap_overflow(&self, order_type: OrderType, side: Side, market: &Market) -> Result<(), ExchangeError> {
        if order_type != OrderType::Market {
            return Ok(());
        }
        let books = self.orderbooks.read().await;
        let Some(book) = books.get(&market.id) else {
            return Ok(());
        };
        match side {
            Side::Buy => {
                if let Some(best) = book.best_ask() {
                    buy_cap(best, market.max_slippage_bps, market.tick_size)?;
                }
            }
            Side::Sell => {
                if let Some(best) = book.best_bid() {
                    sell_cap(best, market.max_slippage_bps, market.tick_size)?;
                }
            }
        }
        Ok(())
    }

    async fn plan_place(
        &self,
        order_id: Uuid,
        command_id: Uuid,
        account_id: Uuid,
        market: &Market,
        base_decimals: u8,
        side: Side,
        order_type: OrderType,
        price: u128,
        size: u128,
    ) -> Result<PlacePlan, ExchangeError> {
        let books = self.orderbooks.read().await;
        let book = books.get(&market.id);
        let (lock_price, match_limit) = match order_type {
            OrderType::Limit => (price, price),
            OrderType::Market => match side {
                Side::Buy => {
                    let best = book.and_then(|book| book.best_ask()).ok_or(ExchangeError::MarketProtection)?;
                    let cap = buy_cap(best, market.max_slippage_bps, market.tick_size)?;
                    let bound = price.min(cap);
                    if best > bound {
                        return Err(ExchangeError::MarketProtection);
                    }
                    (bound, bound)
                }
                Side::Sell => {
                    let best = book.and_then(|book| book.best_bid()).ok_or(ExchangeError::MarketProtection)?;
                    let cap = sell_cap(best, market.max_slippage_bps, market.tick_size)?;
                    let bound = price.max(cap);
                    if best < bound {
                        return Err(ExchangeError::MarketProtection);
                    }
                    (price, bound)
                }
            },
        };
        let now = Utc::now();
        let mut taker = Order {
            id: order_id,
            account_id,
            command_id,
            market_id: market.id.clone(),
            price,
            size,
            side,
            order_type,
            status: OrderStatus::Pending,
            filled_size: 0,
            created_at: now,
            updated_at: now,
            quote_locked: 0,
            lock_price,
        };
        let (lock_token, lock_amount) = match side {
            Side::Buy => (
                market.quote_ticker.clone(),
                quote_amount(lock_price, size, base_decimals)?,
            ),
            Side::Sell => (market.base_ticker.clone(), size),
        };
        if side == Side::Buy {
            taker.quote_locked = lock_amount;
        }
        let matches = match book {
            Some(book) => Matcher::match_order(&taker, book, match_limit),
            None => Vec::new(),
        };
        drop(books);

        let mut lines = Vec::new();
        push_lock(&mut lines, account_id, &lock_token, lock_amount);
        let mut fills = Vec::new();
        let mut taker_filled = 0u128;
        for matched in &matches {
            let fill = matched.size;
            let maker = &matched.maker_order;
            let completes_after = taker_filled + fill;
            let (buyer_account, seller_account, buyer_order, seller_order, buyer_is_taker) = match side {
                Side::Buy => (account_id, maker.account_id, taker.id, maker.id, true),
                Side::Sell => (maker.account_id, account_id, maker.id, taker.id, false),
            };
            let pay = quote_amount(matched.price, fill, base_decimals)?;
            let (buyer_bps, seller_bps) = match side {
                Side::Buy => (market.taker_fee_bps, market.maker_fee_bps),
                Side::Sell => (market.maker_fee_bps, market.taker_fee_bps),
            };
            let buyer_fee = fee_on(fill, buyer_bps)?;
            let seller_fee = fee_on(pay, seller_bps)?;
            let (buyer_locked, buyer_lock_price, buyer_size, buyer_filled_before) = if buyer_is_taker {
                (taker.quote_locked, taker.lock_price, taker.size, taker_filled)
            } else {
                (maker.quote_locked, maker.lock_price, maker.size, maker.filled_size)
            };
            let buyer_completes = buyer_filled_before + fill >= buyer_size;
            let release = buy_slice_release(buyer_lock_price, fill, buyer_locked, buyer_completes, base_decimals)?;
            if release < pay {
                return Err(ExchangeError::InvalidParameter {
                    message: "buy release is below the quote paid".to_string(),
                });
            }
            if buyer_is_taker {
                taker.quote_locked -= release;
            }
            let maker_quote_locked = if buyer_is_taker { maker.quote_locked } else { maker.quote_locked - release };
            let maker_filled = maker.filled_size + fill;
            let maker_status = if maker_filled >= maker.size {
                OrderStatus::Filled
            } else {
                OrderStatus::PartiallyFilled
            };
            push_base_fill(&mut lines, seller_account, buyer_account, &market.base_ticker, fill, buyer_fee);
            push_quote_fill(&mut lines, buyer_account, seller_account, &market.quote_ticker, release, pay, seller_fee);
            let trade = Trade {
                id: Uuid::new_v4(),
                market_id: market.id.clone(),
                buyer_account_id: buyer_account,
                seller_account_id: seller_account,
                buyer_order_id: buyer_order,
                seller_order_id: seller_order,
                price: matched.price,
                size: fill,
                quote_amount: pay,
                buyer_fee,
                seller_fee,
                maker_fee_bps_applied: market.maker_fee_bps,
                taker_fee_bps_applied: market.taker_fee_bps,
                side,
                timestamp: Utc::now(),
            };
            let mut maker_order = maker.clone();
            maker_order.filled_size = maker_filled;
            maker_order.quote_locked = maker_quote_locked;
            maker_order.status = maker_status;
            maker_order.updated_at = Utc::now();
            fills.push(FillPlan {
                trade,
                maker_id: maker.id,
                maker_fill: fill,
                maker_quote_locked,
                maker_filled,
                maker_status,
                maker_order,
            });
            taker_filled = completes_after;
            let _ = buyer_order;
        }
        taker.filled_size = taker_filled;
        let remaining = size - taker_filled;
        let rest = order_type == OrderType::Limit && remaining > 0 && remaining >= market.min_size;
        if !rest && remaining > 0 {
            let (token, amount) = match side {
                Side::Buy => (market.quote_ticker.clone(), taker.quote_locked),
                Side::Sell => (market.base_ticker.clone(), remaining),
            };
            push_unlock(&mut lines, account_id, &token, amount);
            taker.quote_locked = 0;
        }
        taker.status = if taker_filled >= size || (order_type == OrderType::Market && taker_filled > 0) || (!rest && taker_filled > 0) {
            OrderStatus::Filled
        } else if order_type == OrderType::Market {
            OrderStatus::Cancelled
        } else if taker_filled > 0 && rest {
            OrderStatus::PartiallyFilled
        } else if rest {
            OrderStatus::Pending
        } else {
            OrderStatus::Cancelled
        };
        taker.updated_at = Utc::now();
        Ok(PlacePlan { order: taker, rest, fills, lines })
    }

    async fn broadcast_place(&self, plan: &PlacePlan) {
        let mut affected = HashSet::new();
        affected.insert((plan.order.account_id, String::new()));
        for fill in &plan.fills {
            let _ = self.event_tx.send(EngineEvent::TradeExecuted { trade: fill.trade.clone() });
            let _ = self.event_tx.send(EngineEvent::OrderPlaced { order: fill.maker_order.clone() });
            affected.insert((fill.trade.buyer_account_id, fill.trade.market_id.clone()));
            affected.insert((fill.trade.seller_account_id, fill.trade.market_id.clone()));
        }
        if plan.order.filled_size > 0 || plan.rest {
            let _ = self.event_tx.send(EngineEvent::OrderPlaced { order: plan.order.clone() });
        }
        let pairs = plan.lines.iter().filter_map(|line| {
            line.owner_account_id.map(|account_id| (account_id, line.token_ticker.clone()))
        });
        self.broadcast_balances(pairs).await;
        let _ = affected;
    }

    async fn reject_place(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: &str,
        request: &CommandBody,
        ip: Option<&str>,
        response_tx: Option<EngineReply<OrderPlaced>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        let observed = self.write_rejection(command_id, account_id, Some(market_id), "place", request, ip, &error).await;
        reply(response_tx, Err(error));
        observed
    }

    async fn reject_cancel(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        request: &CommandBody,
        ip: Option<&str>,
        response_tx: Option<EngineReply<OrderCancelled>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        let observed = self.write_rejection(command_id, account_id, market_id, "cancel", request, ip, &error).await;
        reply(response_tx, Err(error));
        observed
    }

    async fn reject_cancel_all(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        request: &CommandBody,
        ip: Option<&str>,
        response_tx: Option<EngineReply<OrdersCancelled>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        let observed = self.write_rejection(command_id, account_id, market_id, "cancel_all", request, ip, &error).await;
        reply(response_tx, Err(error));
        observed
    }

    async fn pre_journal<T>(
        &self,
        already_received: bool,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        kind: &str,
        request: &CommandBody,
        ip: Option<&str>,
        response_tx: Option<EngineReply<T>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        if already_received {
            let observed = self.write_rejection(command_id, account_id, market_id, kind, request, ip, &error).await;
            reply(response_tx, Err(error));
            observed
        } else {
            reply(response_tx, Err(error));
            None
        }
    }

    async fn write_rejection(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        kind: &str,
        request: &CommandBody,
        ip: Option<&str>,
        error: &ExchangeError,
    ) -> Option<Observe> {
        let body = json!({ "error": error.to_string(), "code": error_code(error) });
        let status = error_status(error);
        let mut tx = match self.db.begin_transaction().await {
            Ok(tx) => tx,
            Err(error) => {
                log::error!("failed to open rejection transaction: {error}");
                return None;
            }
        };
        if let Err(error) = crate::db::Db::insert_terminal(&mut tx, command_id, account_id, market_id, kind, "rejected", request, status, &body, ip).await {
            log::error!("failed to write rejection: {error}");
            return None;
        }
        if let Err(error) = tx.commit().await {
            log::error!("failed to commit rejection: {error}");
            return None;
        }
        Some(Observe::Rejected)
    }

    async fn open_order_for_cancel(&self, order_id: Uuid, account_id: Uuid) -> Result<Order, ExchangeError> {
        let in_book = {
            let books = self.orderbooks.read().await;
            books.find(order_id)
        };
        let in_db = self.db.find_order(order_id).await?;
        match (in_book, in_db) {
            (Some(order), Some(db_order)) => {
                let open = matches!(db_order.status, OrderStatus::Pending | OrderStatus::PartiallyFilled);
                if order.account_id != account_id || !open {
                    return Err(ExchangeError::OrderNotFound);
                }
                if db_order.account_id != account_id {
                    return Err(ExchangeError::OrderNotFound);
                }
                Ok(order)
            }
            (None, Some(db_order))
                if db_order.account_id == account_id
                    && matches!(db_order.status, OrderStatus::Pending | OrderStatus::PartiallyFilled) =>
            {
                log::error!("open order {order_id} is in the database and missing from the book");
                std::process::exit(1);
            }
            (Some(_), None) => {
                log::error!("book order {order_id} is missing from the database");
                std::process::exit(1);
            }
            _ => Err(ExchangeError::OrderNotFound),
        }
    }

    async fn commit_cancel_like(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        kind: &str,
        request: &CommandBody,
        ip: Option<&str>,
        lines: &[LedgerLine],
        updates: &[(Uuid, u128, OrderStatus)],
        _extra: &[()],
    ) -> Result<(), ExchangeError> {
        let mut tx = self.db.begin_transaction().await?;
        let tx_id = Uuid::new_v4();
        self.db.post_ledger(&mut tx, tx_id, command_id, kind, lines).await?;
        for (order_id, filled, status) in updates {
            crate::db::Db::update_order_fill_tx(&mut tx, *order_id, *filled, *status).await?;
        }
        let body = if kind == "cancel" {
            json!({ "order_id": updates.first().map(|(id, _, _)| id.to_string()).unwrap_or_default() })
        } else {
            let ids: Vec<String> = updates.iter().map(|(id, _, _)| id.to_string()).collect();
            json!({ "cancelled_order_ids": ids, "count": ids.len() })
        };
        crate::db::Db::insert_terminal(&mut tx, command_id, account_id, market_id, kind, "committed", request, 200, &body, ip).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn broadcast_balances(&self, pairs: impl Iterator<Item = (Uuid, String)>) {
        for (account_id, token) in pairs {
            if let Ok(balance) = self.db.get_balance(account_id, &token).await {
                let _ = self.event_tx.send(EngineEvent::BalanceUpdated { balance });
            }
        }
    }

    async fn fail_on_invariant(&self) {
        match invariant_rows(&self.db).await {
            Ok(rows) if rows.is_empty() => {}
            Ok(rows) => {
                log::error!("ledger invariant failed: {rows:?}");
                std::process::exit(1);
            }
            Err(error) => {
                log::error!("ledger invariant query failed: {error}");
                std::process::exit(1);
            }
        }
    }
}

struct FillPlan {
    trade: Trade,
    maker_id: Uuid,
    maker_fill: u128,
    maker_quote_locked: u128,
    maker_filled: u128,
    maker_status: OrderStatus,
    maker_order: Order,
}

struct PlacePlan {
    order: Order,
    rest: bool,
    fills: Vec<FillPlan>,
    lines: Vec<LedgerLine>,
}

fn validate_order(order_type: OrderType, price: u128, size: u128, market: &Market) -> Result<(), ExchangeError> {
    if size == 0 || price == 0 {
        return Err(ExchangeError::InvalidParameter {
            message: "price and size must be greater than zero".to_string(),
        });
    }
    if !price.is_multiple_of(market.tick_size) {
        return Err(ExchangeError::InvalidParameter {
            message: format!("price {price} is not a multiple of tick {}", market.tick_size),
        });
    }
    if order_type == OrderType::Market && price == 0 {
        return Err(ExchangeError::InvalidParameter {
            message: "market order requires a protection price".to_string(),
        });
    }
    if !size.is_multiple_of(market.lot_size) {
        return Err(ExchangeError::InvalidParameter {
            message: format!("size {size} is not a multiple of lot {}", market.lot_size),
        });
    }
    if size < market.min_size {
        return Err(ExchangeError::InvalidParameter {
            message: format!("size {size} is below minimum {}", market.min_size),
        });
    }
    Ok(())
}

fn push_lock(lines: &mut Vec<LedgerLine>, account_id: Uuid, token: &str, amount: u128) {
    if amount == 0 {
        return;
    }
    lines.push(LedgerLine::debit(LedgerAccount::ClientAvailable, Some(account_id), token, amount));
    lines.push(LedgerLine::credit(LedgerAccount::ClientLocked, Some(account_id), token, amount));
}

fn push_unlock(lines: &mut Vec<LedgerLine>, account_id: Uuid, token: &str, amount: u128) {
    if amount == 0 {
        return;
    }
    lines.push(LedgerLine::debit(LedgerAccount::ClientLocked, Some(account_id), token, amount));
    lines.push(LedgerLine::credit(LedgerAccount::ClientAvailable, Some(account_id), token, amount));
}

fn push_base_fill(
    lines: &mut Vec<LedgerLine>,
    seller: Uuid,
    buyer: Uuid,
    token: &str,
    fill: u128,
    buyer_fee: u128,
) {
    if fill == 0 {
        return;
    }
    lines.push(LedgerLine::debit(LedgerAccount::ClientLocked, Some(seller), token, fill));
    let received = fill - buyer_fee;
    if received > 0 {
        lines.push(LedgerLine::credit(LedgerAccount::ClientAvailable, Some(buyer), token, received));
    }
    if buyer_fee > 0 {
        lines.push(LedgerLine::credit(LedgerAccount::Fee, None, token, buyer_fee));
    }
}

fn push_quote_fill(
    lines: &mut Vec<LedgerLine>,
    buyer: Uuid,
    seller: Uuid,
    token: &str,
    release: u128,
    pay: u128,
    seller_fee: u128,
) {
    if release == 0 {
        return;
    }
    lines.push(LedgerLine::debit(LedgerAccount::ClientLocked, Some(buyer), token, release));
    let refund = release - pay;
    if refund > 0 {
        lines.push(LedgerLine::credit(LedgerAccount::ClientAvailable, Some(buyer), token, refund));
    }
    let seller_receives = pay - seller_fee;
    if seller_receives > 0 {
        lines.push(LedgerLine::credit(LedgerAccount::ClientAvailable, Some(seller), token, seller_receives));
    }
    if seller_fee > 0 {
        lines.push(LedgerLine::credit(LedgerAccount::Fee, None, token, seller_fee));
    }
}

fn unlock_of(order: &Order, market: &Market) -> (String, u128) {
    match order.side {
        Side::Buy => (market.quote_ticker.clone(), order.quote_locked),
        Side::Sell => (market.base_ticker.clone(), order.size - order.filled_size),
    }
}

fn reply<T>(response_tx: Option<EngineReply<T>>, result: Result<T, ExchangeError>) {
    if let Some(response_tx) = response_tx {
        let _ = response_tx.send(result);
    }
}

fn finish_place(response_tx: Option<EngineReply<OrderPlaced>>, outcome: Result<StoredOutcome, ExchangeError>) -> Option<Observe> {
    finish(response_tx, outcome, |body| {
        serde_json::from_value(body.clone()).unwrap_or_else(|error| panic!("stored place {error}: {body}"))
    })
}

fn finish_cancel(response_tx: Option<EngineReply<OrderCancelled>>, outcome: Result<StoredOutcome, ExchangeError>) -> Option<Observe> {
    finish(response_tx, outcome, |body| serde_json::from_value(body).unwrap_or(OrderCancelled { order_id: String::new() }))
}

fn finish_cancel_all(response_tx: Option<EngineReply<OrdersCancelled>>, outcome: Result<StoredOutcome, ExchangeError>) -> Option<Observe> {
    finish(response_tx, outcome, |body| {
        serde_json::from_value(body).unwrap_or(OrdersCancelled { cancelled_order_ids: Vec::new(), count: 0 })
    })
}

fn finish<T>(
    response_tx: Option<EngineReply<T>>,
    outcome: Result<StoredOutcome, ExchangeError>,
    decode: impl FnOnce(Value) -> T,
) -> Option<Observe> {
    match outcome {
        Ok(stored) if stored.state == "committed" => {
            reply(response_tx, Ok(decode(stored.body)));
            None
        }
        Ok(stored) => {
            let message = stored.body.get("error").and_then(|v| v.as_str()).unwrap_or("rejected").to_string();
            let code = stored.body.get("code").and_then(|v| v.as_str()).unwrap_or("INVALID_PARAMETER").to_string();
            reply(response_tx, Err(ExchangeError::StoredFailure { message, code }));
            None
        }
        Err(error) => {
            reply(response_tx, Err(error));
            None
        }
    }
}

fn is_business_rejection(error: &ExchangeError) -> bool {
    matches!(
        error,
        ExchangeError::InsufficientBalance { .. }
            | ExchangeError::MarketProtection
            | ExchangeError::InvalidParameter { .. }
            | ExchangeError::OrderNotFound
    )
}

fn error_code(error: &ExchangeError) -> String {
    match error {
        ExchangeError::InsufficientBalance { .. } => "INSUFFICIENT_BALANCE".to_string(),
        ExchangeError::MarketProtection => "MARKET_PROTECTION".to_string(),
        ExchangeError::OrderNotFound => "ORDER_NOT_FOUND".to_string(),
        ExchangeError::InvalidParameter { .. } => "INVALID_PARAMETER".to_string(),
        ExchangeError::StoredFailure { code, .. } => code.clone(),
        other => other.to_string(),
    }
}

fn error_status(error: &ExchangeError) -> u16 {
    match error {
        ExchangeError::OrderNotFound => 404,
        ExchangeError::CommandConflict => 409,
        ExchangeError::Forbidden => 403,
        ExchangeError::Unauthenticated | ExchangeError::BadSignature => 401,
        _ => 400,
    }
}

pub async fn invariant_rows(db: &crate::db::Db) -> Result<Vec<String>, ExchangeError> {
    use sqlx::Row;
    let sql = include_str!("../../../../scripts/postgres/ledger_invariants.sql");
    let sql = sql.trim().trim_end_matches(';');
    let rows = sqlx::query(sql).fetch_all(&db.postgres).await?;
    Ok(rows
        .iter()
        .map(|row| {
            let check: String = row.get(0);
            let left: String = row.get(1);
            let right: String = row.get(2);
            format!("{check} {left} {right}")
        })
        .collect())
}
