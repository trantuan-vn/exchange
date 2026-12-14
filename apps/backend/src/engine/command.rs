use std::collections::{HashMap, HashSet};

use chrono::Utc;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::db::events::StoredOutcome;
use crate::db::ledger::{LedgerAccount, LedgerLine};
use crate::db::tax::{StatementLine, StatementRole, TaxWithholding};
use crate::db::{Db, Postgres, Transaction};
use crate::engine::matcher::Matcher;
use crate::engine::math::{buy_cap, buy_slice_release, quote_amount, sell_cap};
use crate::errors::ExchangeError;
use crate::fault;
use crate::ledger::codes;
use crate::ledger::money::{fill_amounts, FillAmounts, FillRates, Rounding, Withholding};
use crate::ledger::TaxTreatment;
use crate::models::api::{OrderCancelled, OrderPlaced, OrdersCancelled};
use crate::models::domain::{
    CommandBody, CommandOrigin, EngineEvent, EngineReply, Market, Order, OrderStatus, OrderType,
    PartyKind, Side, Trade,
};

use super::{gates, EngineCore};

#[derive(Clone, Copy)]
pub(super) enum Observe {
    Committed,
    Rejected,
}

impl EngineCore {
    pub(super) async fn handle_place(
        &self,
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
            device_id,
            source,
            response_tx,
        } = command;
        let origin = CommandOrigin {
            ip,
            device_id,
            source,
        };

        if let Some(outcome) = self.known_outcome(command_id, account_id, &request).await {
            return finish_place(response_tx, outcome);
        }

        // A replay keeps the IP stored on `received`; only a fresh command is held to it.
        if !already_received {
            if let Err(error) = gates::client_ip(origin.ip.as_deref()) {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        Some(&market_id),
                        "place",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
        }
        let market = match self.gate_place(account_id, &market_id, side).await {
            Ok((_, market)) => market,
            Err(error) => {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        Some(&market_id),
                        "place",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await
            }
        };
        let base = match self.db.get_token(&market.base_ticker).await {
            Ok(token) => token,
            Err(error) => {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        Some(&market_id),
                        "place",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await
            }
        };

        if let Err(error) = validate_order(order_type, price, size, &market) {
            return self
                .pre_journal(
                    already_received,
                    command_id,
                    account_id,
                    Some(&market_id),
                    "place",
                    &request,
                    &origin,
                    response_tx,
                    error,
                )
                .await;
        }
        if let Err(error) = self.cap_overflow(order_type, side, &market).await {
            return self
                .pre_journal(
                    already_received,
                    command_id,
                    account_id,
                    Some(&market_id),
                    "place",
                    &request,
                    &origin,
                    response_tx,
                    error,
                )
                .await;
        }
        if let Err(error) = self.gate_fee_schedule(&market).await {
            return self
                .pre_journal(
                    already_received,
                    command_id,
                    account_id,
                    Some(&market_id),
                    "place",
                    &request,
                    &origin,
                    response_tx,
                    error,
                )
                .await;
        }
        if !already_received {
            if let Err(error) = self
                .gate_risk(
                    account_id,
                    &market,
                    base.decimals,
                    side,
                    order_type,
                    price,
                    size,
                    origin.source,
                )
                .await
            {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        Some(&market_id),
                        "place",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
        }
        if !already_received {
            if let Err(error) = self
                .gate_available(
                    account_id,
                    &market,
                    base.decimals,
                    side,
                    order_type,
                    price,
                    size,
                )
                .await
            {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        Some(&market_id),
                        "place",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
        }
        let match_keys = match self.db.account_match_keys(account_id).await {
            Ok(keys) => keys,
            Err(error) => {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        Some(&market_id),
                        "place",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await
            }
        };

        if !already_received {
            if let Err(error) = self.gate_house_entry(account_id, &market, side).await {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        Some(&market_id),
                        "place",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
            if let Err(error) = self
                .db
                .insert_received(
                    command_id,
                    account_id,
                    Some(&market_id),
                    "place",
                    &request,
                    &origin,
                )
                .await
            {
                reply(response_tx, Err(error));
                return None;
            }
            fault::check("after_received");
        }

        let plan = match self
            .plan_place(
                order_id,
                command_id,
                account_id,
                &market,
                base.decimals,
                side,
                order_type,
                price,
                size,
                match_keys,
            )
            .await
        {
            Ok(plan) => plan,
            Err(error) if is_business_rejection(&error) => {
                return self
                    .reject_place(
                        command_id,
                        account_id,
                        &market_id,
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
            Err(error) => {
                reply(response_tx, Err(error));
                return None;
            }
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
            // Trades go in before the ledger: fill lines reference `trades.id`.
            crate::db::Db::insert_order_tx(&mut tx, &plan.order, &origin).await?;
            for fill in &plan.fills {
                crate::db::Db::update_order_fill_tx(
                    &mut tx,
                    fill.maker_id,
                    fill.maker_filled,
                    fill.maker_status,
                )
                .await?;
                crate::db::Db::insert_trade_tx(&mut tx, &fill.trade).await?;
            }
            self.guard_house_cap(&mut tx, account_id, &plan.lock_token, plan.lock_amount)
                .await?;
            self.db
                .post_ledger(&mut tx, tx_id, command_id, "place", &plan.lines)
                .await?;
            for fill in &plan.fills {
                crate::ops::record_trade_pool(
                    &mut tx,
                    &plan.quote_ticker,
                    &plan.base_ticker,
                    &fill.trade,
                )
                .await?;
            }
            for fill in &plan.fills {
                record_fill_tax(&mut tx, &plan.base_ticker, fill).await?;
            }
            if let Some(schedule_id) = plan.fee_schedule_id {
                let mut order_ids = vec![plan.order.id];
                order_ids.extend(plan.fills.iter().map(|fill| fill.maker_id));
                crate::db::Db::set_orders_fee_schedule_tx(&mut tx, &order_ids, schedule_id).await?;
            }
            let body = serde_json::to_value(OrderPlaced {
                order: plan.order.clone().into(),
                trades: plan
                    .fills
                    .iter()
                    .map(|fill| fill.trade.clone().into())
                    .collect(),
            })
            .unwrap_or(Value::Null);
            crate::db::Db::insert_terminal(
                &mut tx,
                command_id,
                account_id,
                Some(&market_id),
                "place",
                "committed",
                &request,
                200,
                &body,
                &origin,
            )
            .await?;
            let fills: Vec<super::seq::MakerApply> = plan
                .fills
                .iter()
                .map(|fill| super::seq::MakerApply {
                    order_id: fill.maker_id,
                    fill_size: fill.maker_fill,
                    quote_locked: fill.maker_quote_locked,
                })
                .collect();
            let apply = super::seq::place_apply(&fills, plan.rest.then_some(&plan.order));
            let market_seq = self
                .seal_market(
                    &mut tx,
                    command_id,
                    &super::seq::SeqRow {
                        market_id: market_id.clone(),
                        kind: "place".to_string(),
                        state: "committed".to_string(),
                        apply,
                    },
                )
                .await?;
            tx.commit().await.map_err(ExchangeError::from_raised)?;
            Ok::<_, ExchangeError>(market_seq)
        }
        .await;

        if commit.is_ok() && !plan.fills.is_empty() {
            if let Err(error) = crate::ops::circuit_after_trade(&self.db, &market_id).await {
                log::error!("circuit breaker: {error}");
            }
        }

        let market_seq = match commit {
            Ok(market_seq) => market_seq,
            Err(error) if is_business_rejection(&error) => {
                return self
                    .reject_place(
                        command_id,
                        account_id,
                        &market_id,
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
            Err(error) => {
                reply(response_tx, Err(error));
                return None;
            }
        };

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
        self.broadcast_place(&plan, market_seq).await;
        super::seq::publish_after_commit(
            serde_json::json!({
                "market_id": market_id,
                "market_seq": market_seq,
            }),
            self.fail_bus,
        )
        .await;
        let clickhouse = self.db.clone();
        let trades: Vec<Trade> = plan.fills.iter().map(|fill| fill.trade.clone()).collect();
        tokio::spawn(async move {
            for trade in trades {
                if let Err(error) = clickhouse.insert_trade_to_clickhouse(&trade).await {
                    log::warn!("clickhouse trade insert failed: {error}");
                }
            }
        });
        self.fail_on_invariant(command_id).await;
        let placed = OrderPlaced {
            order: plan.order.into(),
            trades: plan
                .fills
                .into_iter()
                .map(|fill| fill.trade.into())
                .collect(),
        };
        reply(response_tx, Ok(placed));
        Some(Observe::Committed)
    }

    pub(super) async fn handle_cancel(
        &self,
        command: crate::models::domain::CancelCommand,
        already_received: bool,
    ) -> Option<Observe> {
        let crate::models::domain::CancelCommand {
            command_id,
            account_id,
            order_id,
            request,
            ip,
            device_id,
            response_tx,
        } = command;
        let origin = CommandOrigin {
            ip,
            device_id,
            source: None,
        };
        if let Some(outcome) = self.known_outcome(command_id, account_id, &request).await {
            return finish_cancel(response_tx, outcome);
        }
        if !already_received {
            if let Err(error) = gates::client_ip(origin.ip.as_deref()) {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        None,
                        "cancel",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
        }
        if let Err(error) = self.gate_cancel(account_id).await {
            return self
                .pre_journal(
                    already_received,
                    command_id,
                    account_id,
                    None,
                    "cancel",
                    &request,
                    &origin,
                    response_tx,
                    error,
                )
                .await;
        }
        if !already_received {
            if let Err(error) = self
                .db
                .insert_received(command_id, account_id, None, "cancel", &request, &origin)
                .await
            {
                reply(response_tx, Err(error));
                return None;
            }
            fault::check("after_received");
        }
        let order = match self.open_order_for_cancel(order_id, account_id).await {
            Ok(order) => order,
            Err(error) => {
                return self
                    .reject_cancel(
                        command_id,
                        account_id,
                        None,
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await
            }
        };
        let market = match self.db.get_market(&order.market_id).await {
            Ok(market) => market,
            Err(error) => {
                return self
                    .reject_cancel(
                        command_id,
                        account_id,
                        Some(&order.market_id),
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await
            }
        };
        let (token, amount) = unlock_of(&order, &market);
        let house = self
            .db
            .get_account(account_id)
            .await
            .map(|account| account.kind == "house")
            .unwrap_or(false);
        let mut lines = Vec::new();
        push_unlock(&mut lines, account_id, &token, amount, house);
        let rows = vec![super::seq::SeqRow {
            market_id: order.market_id.clone(),
            kind: "cancel".to_string(),
            state: "committed".to_string(),
            apply: super::seq::cancel_apply(&[order.id]),
        }];
        let seqs = match self
            .commit_cancel_like(
                command_id,
                account_id,
                Some(&order.market_id),
                "cancel",
                &request,
                &origin,
                &lines,
                &[(order.id, order.filled_size, OrderStatus::Cancelled)],
                &rows,
            )
            .await
        {
            Ok(seqs) => seqs,
            Err(error) if is_business_rejection(&error) => {
                return self
                    .reject_cancel(
                        command_id,
                        account_id,
                        Some(&order.market_id),
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
            Err(error) => {
                reply(response_tx, Err(error));
                return None;
            }
        };
        fault::check("after_commit");
        {
            let mut books = self.orderbooks.write().await;
            let _ = books.cancel_order(order.id, account_id);
        }
        let market_seq = seqs.first().map(|(_, seq)| *seq).unwrap_or(0);
        super::seq::publish_after_commit(
            serde_json::json!({
                "market_id": order.market_id,
                "market_seq": market_seq,
            }),
            self.fail_bus,
        )
        .await;
        self.emit(EngineEvent::OrderCancelled {
            order_id: order.id,
            account_id,
            market_seq,
        })
        .await;
        self.broadcast_balances([(account_id, token)].into_iter())
            .await;
        self.fail_on_invariant(command_id).await;
        reply(
            response_tx,
            Ok(OrderCancelled {
                order_id: order.id.to_string(),
            }),
        );
        Some(Observe::Committed)
    }

    pub(super) async fn handle_cancel_all(
        &self,
        command: crate::models::domain::CancelAllCommand,
        already_received: bool,
    ) -> Option<Observe> {
        let crate::models::domain::CancelAllCommand {
            command_id,
            account_id,
            market_id,
            request,
            ip,
            device_id,
            response_tx,
        } = command;
        let origin = CommandOrigin {
            ip,
            device_id,
            source: None,
        };
        if let Some(outcome) = self.known_outcome(command_id, account_id, &request).await {
            return finish_cancel_all(response_tx, outcome);
        }
        if !already_received {
            if let Err(error) = gates::client_ip(origin.ip.as_deref()) {
                return self
                    .pre_journal(
                        already_received,
                        command_id,
                        account_id,
                        market_id.as_deref(),
                        "cancel_all",
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
        }
        if let Err(error) = self.gate_cancel(account_id).await {
            return self
                .pre_journal(
                    already_received,
                    command_id,
                    account_id,
                    market_id.as_deref(),
                    "cancel_all",
                    &request,
                    &origin,
                    response_tx,
                    error,
                )
                .await;
        }
        if !already_received {
            if let Err(error) = self
                .db
                .insert_received(
                    command_id,
                    account_id,
                    market_id.as_deref(),
                    "cancel_all",
                    &request,
                    &origin,
                )
                .await
            {
                reply(response_tx, Err(error));
                return None;
            }
            fault::check("after_received");
        }
        let orders = {
            let books = self.orderbooks.read().await;
            let mut found = Vec::new();
            for (id, book) in books.iter() {
                if market_id
                    .as_ref()
                    .is_some_and(|market| market != id.as_str())
                {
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
            if self
                .open_order_for_cancel(order.id, account_id)
                .await
                .is_err()
            {
                log::error!("cancel-all saw a book order that is not an open database order");
                std::process::exit(1);
            }
        }
        let house = self
            .db
            .get_account(account_id)
            .await
            .map(|account| account.kind == "house")
            .unwrap_or(false);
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
            push_unlock(&mut lines, account_id, &token, amount, house);
            if amount > 0 {
                affected.insert((account_id, token));
            }
            updates.push((order.id, order.filled_size, OrderStatus::Cancelled));
            ids.push(order.id.to_string());
        }
        let mut by_market: HashMap<String, Vec<Uuid>> = HashMap::new();
        for order in &orders {
            by_market
                .entry(order.market_id.clone())
                .or_default()
                .push(order.id);
        }
        if let Some(market) = &market_id {
            by_market.entry(market.clone()).or_default();
        }
        let rows: Vec<super::seq::SeqRow> = if market_id.is_none() && orders.is_empty() {
            Vec::new()
        } else {
            by_market
                .iter()
                .map(|(market, order_ids)| super::seq::SeqRow {
                    market_id: market.clone(),
                    kind: "cancel_all".to_string(),
                    state: "committed".to_string(),
                    apply: super::seq::cancel_apply(order_ids),
                })
                .collect()
        };
        let seqs = match self
            .commit_cancel_like(
                command_id,
                account_id,
                market_id.as_deref(),
                "cancel_all",
                &request,
                &origin,
                &lines,
                &updates,
                &rows,
            )
            .await
        {
            Ok(seqs) => seqs,
            Err(error) if is_business_rejection(&error) => {
                return self
                    .reject_cancel_all(
                        command_id,
                        account_id,
                        market_id.as_deref(),
                        &request,
                        &origin,
                        response_tx,
                        error,
                    )
                    .await;
            }
            Err(error) => {
                reply(response_tx, Err(error));
                return None;
            }
        };
        fault::check("after_commit");
        {
            let mut books = self.orderbooks.write().await;
            let _ = books.cancel_all_orders(account_id, market_id.as_deref());
        }
        for order in &orders {
            let market_seq = seqs
                .iter()
                .find(|(market, _)| market == &order.market_id)
                .map(|(_, seq)| *seq)
                .unwrap_or(0);
            self.emit(EngineEvent::OrderCancelled {
                order_id: order.id,
                account_id,
                market_seq,
            })
            .await;
        }
        self.broadcast_balances(affected.into_iter()).await;
        self.fail_on_invariant(command_id).await;
        let count = ids.len();
        reply(
            response_tx,
            Ok(OrdersCancelled {
                cancelled_order_ids: ids,
                count,
            }),
        );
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

    async fn cap_overflow(
        &self,
        order_type: OrderType,
        side: Side,
        market: &Market,
    ) -> Result<(), ExchangeError> {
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
        match_keys: Vec<Vec<u8>>,
    ) -> Result<PlacePlan, ExchangeError> {
        let books = self.orderbooks.read().await;
        let book = books.get(&market.id);
        let (lock_price, match_limit) = match order_type {
            OrderType::Limit => (price, price),
            OrderType::Market => match side {
                Side::Buy => {
                    let best = book
                        .and_then(|book| book.best_ask())
                        .ok_or(ExchangeError::MarketProtection)?;
                    let cap = buy_cap(best, market.max_slippage_bps, market.tick_size)?;
                    let bound = price.min(cap);
                    if best > bound {
                        return Err(ExchangeError::MarketProtection);
                    }
                    (bound, bound)
                }
                Side::Sell => {
                    let best = book
                        .and_then(|book| book.best_bid())
                        .ok_or(ExchangeError::MarketProtection)?;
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
            match_keys,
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

        let match_time = Utc::now();
        let rates = self.db.fee_rates(market, match_time).await?;
        let regime: String = sqlx::query_scalar("SELECT regime::text FROM venues WHERE id = $1")
            .bind(&market.venue_id)
            .fetch_one(&self.db.postgres)
            .await?;
        let policy_bps: Option<i32> = if regime == "licensed_foreign" && !matches.is_empty() {
            sqlx::query_scalar(
                "SELECT bps FROM tax_policies
                 WHERE venue_id = $1 AND effective_at <= $2
                 ORDER BY effective_at DESC LIMIT 1",
            )
            .bind(&market.venue_id)
            .bind(match_time)
            .fetch_optional(&self.db.postgres)
            .await?
        } else {
            None
        };
        let tax_parameter = if matches.is_empty() || regime == "licensed_foreign" {
            None
        } else {
            match self
                .db
                .effective_tax_parameter(&market.venue_id, match_time)
                .await?
            {
                Some(parameter) => Some(parameter),
                None if market.venue_id == crate::venue::VN => {
                    return Err(ExchangeError::InvalidParameter {
                        message: "no tax parameter is in effect".to_string(),
                    });
                }
                None => None,
            }
        };
        let mut party_kinds: HashMap<Uuid, Option<PartyKind>> = HashMap::new();
        let mut houses: HashMap<Uuid, bool> = HashMap::new();
        let taker_house = self.remember_house(&mut houses, account_id).await?;

        let mut lines = Vec::new();
        push_lock(
            &mut lines,
            account_id,
            &lock_token,
            lock_amount,
            taker_house,
        );
        let mut fills = Vec::new();
        let mut taker_filled = 0u128;
        for matched in &matches {
            let fill = matched.size;
            let maker = &matched.maker_order;
            let completes_after = taker_filled + fill;
            let (buyer_account, seller_account, buyer_order, seller_order, buyer_is_taker) =
                match side {
                    Side::Buy => (account_id, maker.account_id, taker.id, maker.id, true),
                    Side::Sell => (maker.account_id, account_id, maker.id, taker.id, false),
                };
            let (buyer_fee_bps, seller_fee_bps) = match side {
                Side::Buy => (rates.taker_fee_bps, rates.maker_fee_bps),
                Side::Sell => (rates.maker_fee_bps, rates.taker_fee_bps),
            };
            let buyer_treatment = if regime == "licensed_foreign" {
                TaxTreatment::None
            } else {
                TaxTreatment::of(party_kind(&self.db, &mut party_kinds, buyer_account).await?)
            };
            let seller_treatment = if regime == "licensed_foreign" {
                TaxTreatment::None
            } else {
                TaxTreatment::of(party_kind(&self.db, &mut party_kinds, seller_account).await?)
            };
            let withholding = if regime == "licensed_foreign" {
                policy_bps.filter(|bps| *bps > 0).map(|bps| Withholding {
                    bps,
                    rounding: Rounding::Up,
                })
            } else {
                match (seller_treatment, &tax_parameter) {
                    (TaxTreatment::Withholding, Some(parameter)) => Some(parameter.withholding()),
                    _ => None,
                }
            };
            let amounts = fill_amounts(
                matched.price,
                fill,
                base_decimals,
                FillRates {
                    buyer_fee_bps,
                    seller_fee_bps,
                    vat_bps: rates.vat_bps,
                    withholding,
                },
            )?;
            let pay = amounts.pay;
            let (buyer_locked, buyer_lock_price, buyer_size, buyer_filled_before) =
                if buyer_is_taker {
                    (
                        taker.quote_locked,
                        taker.lock_price,
                        taker.size,
                        taker_filled,
                    )
                } else {
                    (
                        maker.quote_locked,
                        maker.lock_price,
                        maker.size,
                        maker.filled_size,
                    )
                };
            let buyer_completes = buyer_filled_before + fill >= buyer_size;
            let release = buy_slice_release(
                buyer_lock_price,
                fill,
                buyer_locked,
                buyer_completes,
                base_decimals,
            )?;
            if release < pay {
                return Err(ExchangeError::InvalidParameter {
                    message: "buy release is below the quote paid".to_string(),
                });
            }
            if buyer_is_taker {
                taker.quote_locked -= release;
            }
            let maker_quote_locked = if buyer_is_taker {
                maker.quote_locked
            } else {
                maker.quote_locked - release
            };
            let maker_filled = maker.filled_size + fill;
            let maker_status = if maker_filled >= maker.size {
                OrderStatus::Filled
            } else {
                OrderStatus::PartiallyFilled
            };
            let trade_id = Uuid::new_v4();
            let buyer_house = self.remember_house(&mut houses, buyer_account).await?;
            let seller_house = self.remember_house(&mut houses, seller_account).await?;
            push_base_fill(
                &mut lines,
                trade_id,
                seller_account,
                buyer_account,
                &market.base_ticker,
                fill,
                &amounts,
                seller_house,
                buyer_house,
            );
            push_quote_fill(
                &mut lines,
                trade_id,
                buyer_account,
                seller_account,
                &market.quote_ticker,
                release,
                &amounts,
                buyer_house,
                seller_house,
            );
            let trade = Trade {
                id: trade_id,
                market_id: market.id.clone(),
                buyer_account_id: buyer_account,
                seller_account_id: seller_account,
                buyer_order_id: buyer_order,
                seller_order_id: seller_order,
                price: matched.price,
                size: fill,
                quote_amount: pay,
                buyer_fee: amounts.buyer_fee,
                seller_fee: amounts.seller_fee,
                maker_fee_bps_applied: rates.maker_fee_bps,
                taker_fee_bps_applied: rates.taker_fee_bps,
                side,
                timestamp: Utc::now(),
                fee_schedule_id: rates.schedule_id,
                buyer_vat: amounts.buyer_vat,
                seller_vat: amounts.seller_vat,
                tax_amount: amounts.tax,
                tax_parameter_id: tax_parameter.as_ref().map(|parameter| parameter.id),
            };
            let tax = FillTax {
                withholding: match &tax_parameter {
                    Some(parameter) if amounts.tax > 0 => Some(TaxWithholding {
                        venue_id: market.venue_id.clone(),
                        trade_id,
                        seller_account_id: seller_account,
                        quote_amount: pay,
                        tax_amount: amounts.tax,
                        withholding_bps: parameter.withholding_bps,
                        rounding: parameter.rounding,
                        parameter_id: parameter.id,
                    }),
                    _ => None,
                },
                lot_size: (buyer_treatment == TaxTreatment::CostBasis)
                    .then_some(amounts.buyer_receives),
                disposal_proceeds: (seller_treatment == TaxTreatment::CostBasis)
                    .then(|| amounts.proceeds()),
            };
            let mut maker_order = maker.clone();
            maker_order.filled_size = maker_filled;
            maker_order.quote_locked = maker_quote_locked;
            maker_order.status = maker_status;
            maker_order.updated_at = Utc::now();
            fills.push(FillPlan {
                trade,
                tax,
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
            push_unlock(&mut lines, account_id, &token, amount, taker_house);
            taker.quote_locked = 0;
        }
        taker.status = if taker_filled >= size
            || (order_type == OrderType::Market && taker_filled > 0)
            || (!rest && taker_filled > 0)
        {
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
        Ok(PlacePlan {
            order: taker,
            rest,
            fills,
            lines,
            base_ticker: market.base_ticker.clone(),
            quote_ticker: market.quote_ticker.clone(),
            fee_schedule_id: rates.schedule_id,
            lock_token,
            lock_amount,
        })
    }

    async fn broadcast_place(&self, plan: &PlacePlan, market_seq: i64) {
        let mut affected = HashSet::new();
        affected.insert((plan.order.account_id, String::new()));
        for fill in &plan.fills {
            self.emit(EngineEvent::TradeExecuted {
                trade: fill.trade.clone(),
                market_seq,
            })
            .await;
            self.emit(EngineEvent::OrderPlaced {
                order: fill.maker_order.clone(),
                market_seq,
            })
            .await;
            affected.insert((fill.trade.buyer_account_id, fill.trade.market_id.clone()));
            affected.insert((fill.trade.seller_account_id, fill.trade.market_id.clone()));
        }
        if plan.order.filled_size > 0 || plan.rest {
            self.emit(EngineEvent::OrderPlaced {
                order: plan.order.clone(),
                market_seq,
            })
            .await;
        }
        let pairs = plan.lines.iter().filter_map(|line| {
            line.owner_account_id
                .map(|account_id| (account_id, line.token_ticker.clone()))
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
        origin: &CommandOrigin,
        response_tx: Option<EngineReply<OrderPlaced>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        let observed = self
            .write_rejection(
                command_id,
                account_id,
                Some(market_id),
                "place",
                request,
                origin,
                &error,
            )
            .await;
        reply(response_tx, Err(error));
        observed
    }

    async fn reject_cancel(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        request: &CommandBody,
        origin: &CommandOrigin,
        response_tx: Option<EngineReply<OrderCancelled>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        let observed = self
            .write_rejection(
                command_id, account_id, market_id, "cancel", request, origin, &error,
            )
            .await;
        reply(response_tx, Err(error));
        observed
    }

    async fn reject_cancel_all(
        &self,
        command_id: Uuid,
        account_id: Uuid,
        market_id: Option<&str>,
        request: &CommandBody,
        origin: &CommandOrigin,
        response_tx: Option<EngineReply<OrdersCancelled>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        let observed = self
            .write_rejection(
                command_id,
                account_id,
                market_id,
                "cancel_all",
                request,
                origin,
                &error,
            )
            .await;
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
        origin: &CommandOrigin,
        response_tx: Option<EngineReply<T>>,
        error: ExchangeError,
    ) -> Option<Observe> {
        if already_received {
            let observed = self
                .write_rejection(
                    command_id, account_id, market_id, kind, request, origin, &error,
                )
                .await;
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
        origin: &CommandOrigin,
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
        if let Err(error) = crate::db::Db::insert_terminal(
            &mut tx, command_id, account_id, market_id, kind, "rejected", request, status, &body,
            origin,
        )
        .await
        {
            log::error!("failed to write rejection: {error}");
            return None;
        }
        if let Some(market) = market_id {
            let row = super::seq::SeqRow {
                market_id: market.to_string(),
                kind: kind.to_string(),
                state: "rejected".to_string(),
                apply: super::seq::empty_apply(),
            };
            if let Err(error) = self.seal_market(&mut tx, command_id, &row).await {
                log::error!("failed to write rejection seq: {error}");
                return None;
            }
        } else if let Err(error) = super::fence::lock_epoch(
            &mut tx,
            self.fence_epoch.load(std::sync::atomic::Ordering::SeqCst),
        )
        .await
        {
            log::error!("failed to lock fence for rejection: {error}");
            return None;
        }
        if let Err(error) = tx.commit().await {
            log::error!("failed to commit rejection: {error}");
            return None;
        }
        Some(Observe::Rejected)
    }

    async fn open_order_for_cancel(
        &self,
        order_id: Uuid,
        account_id: Uuid,
    ) -> Result<Order, ExchangeError> {
        let in_book = {
            let books = self.orderbooks.read().await;
            books.find(order_id)
        };
        let in_db = self.db.find_order(order_id).await?;
        match (in_book, in_db) {
            (Some(order), Some(db_order)) => {
                let open = matches!(
                    db_order.status,
                    OrderStatus::Pending | OrderStatus::PartiallyFilled
                );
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
                    && matches!(
                        db_order.status,
                        OrderStatus::Pending | OrderStatus::PartiallyFilled
                    ) =>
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
        origin: &CommandOrigin,
        lines: &[LedgerLine],
        updates: &[(Uuid, u128, OrderStatus)],
        rows: &[super::seq::SeqRow],
    ) -> Result<Vec<(String, i64)>, ExchangeError> {
        let mut tx = self.db.begin_transaction().await?;
        let tx_id = Uuid::new_v4();
        self.db
            .post_ledger(&mut tx, tx_id, command_id, kind, lines)
            .await?;
        for (order_id, filled, status) in updates {
            crate::db::Db::update_order_fill_tx(&mut tx, *order_id, *filled, *status).await?;
        }
        let body = if kind == "cancel" {
            json!({ "order_id": updates.first().map(|(id, _, _)| id.to_string()).unwrap_or_default() })
        } else {
            let ids: Vec<String> = updates.iter().map(|(id, _, _)| id.to_string()).collect();
            json!({ "cancelled_order_ids": ids, "count": ids.len() })
        };
        crate::db::Db::insert_terminal(
            &mut tx,
            command_id,
            account_id,
            market_id,
            kind,
            "committed",
            request,
            200,
            &body,
            origin,
        )
        .await?;
        let mut seqs = Vec::new();
        for row in rows {
            let seq = self.seal_market(&mut tx, command_id, row).await?;
            seqs.push((row.market_id.clone(), seq));
        }
        if rows.is_empty() {
            super::fence::lock_epoch(
                &mut tx,
                self.fence_epoch.load(std::sync::atomic::Ordering::SeqCst),
            )
            .await?;
        }
        tx.commit().await.map_err(ExchangeError::from_raised)?;
        for (market, seq) in &seqs {
            super::seq::publish_after_commit(
                json!({ "market_id": market, "market_seq": seq }),
                self.fail_bus,
            )
            .await;
        }
        Ok(seqs)
    }

    async fn seal_market(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        command_id: Uuid,
        row: &super::seq::SeqRow,
    ) -> Result<i64, ExchangeError> {
        let _epoch = super::fence::lock_epoch(
            tx,
            self.fence_epoch.load(std::sync::atomic::Ordering::SeqCst),
        )
        .await?;
        super::seq::insert(tx, command_id, _epoch, row).await
    }

    async fn emit(&self, event: EngineEvent) {
        super::bus::relay(&event, self.fail_bus).await;
        let _ = self.event_tx.send(event);
    }

    async fn broadcast_balances(&self, pairs: impl Iterator<Item = (Uuid, String)>) {
        for (account_id, token) in pairs {
            if let Ok(balance) = self.db.get_balance(account_id, &token).await {
                self.emit(EngineEvent::BalanceUpdated { balance }).await;
            }
        }
    }

    async fn fail_on_invariant(&self, command_id: Uuid) {
        let rows = match invariant_rows(&self.db).await {
            Ok(rows) => rows,
            Err(error) => {
                log::error!("ledger invariant query failed: {error}");
                std::process::exit(1);
            }
        };
        let mut violations = Vec::new();
        for row in rows {
            let Some(other) = dangling_command_id(&row) else {
                violations.push(row);
                continue;
            };
            if other == command_id {
                violations.push(row);
                continue;
            }
            let in_flight = self
                .inflight_commands
                .lock()
                .expect("inflight commands")
                .contains(&other);
            if in_flight {
                continue;
            }
            match command_reached_terminal(&self.db, other).await {
                Ok(true) => {}
                Ok(false) => violations.push(row),
                Err(error) => {
                    log::error!("ledger invariant query failed: {error}");
                    std::process::exit(1);
                }
            }
        }
        if !violations.is_empty() {
            log::error!("ledger invariant failed: {violations:?}");
            std::process::exit(1);
        }
    }
}

fn dangling_command_id(row: &str) -> Option<Uuid> {
    let rest = row.strip_prefix("dangling_received ")?;
    let id = rest.split_whitespace().next()?;
    Uuid::parse_str(id).ok()
}

async fn command_reached_terminal(db: &Db, command_id: Uuid) -> Result<bool, ExchangeError> {
    let found: Option<i32> = sqlx::query_scalar(
        "SELECT 1 FROM engine_events WHERE command_id = $1 AND state IN ('committed', 'rejected') LIMIT 1",
    )
    .bind(command_id)
    .fetch_optional(&db.postgres)
    .await
    .map_err(ExchangeError::from_raised)?;
    Ok(found.is_some())
}

struct FillPlan {
    trade: Trade,
    tax: FillTax,
    maker_id: Uuid,
    maker_fill: u128,
    maker_quote_locked: u128,
    maker_filled: u128,
    maker_status: OrderStatus,
    maker_order: Order,
}

/// Tax-ledger rows of one slice beyond the two statement lines.
struct FillTax {
    /// Present only when the slice withholds a non-zero tax.
    withholding: Option<TaxWithholding>,
    /// `vn_organization` buyer: size of the lot to open.
    lot_size: Option<u128>,
    /// `vn_organization` seller: proceeds to spread over the disposed lots.
    disposal_proceeds: Option<u128>,
}

struct PlacePlan {
    order: Order,
    rest: bool,
    fills: Vec<FillPlan>,
    lines: Vec<LedgerLine>,
    base_ticker: String,
    quote_ticker: String,
    fee_schedule_id: Option<Uuid>,
    lock_token: String,
    lock_amount: u128,
}

async fn party_kind(
    db: &Db,
    cache: &mut HashMap<Uuid, Option<PartyKind>>,
    account_id: Uuid,
) -> Result<Option<PartyKind>, ExchangeError> {
    if let Some(kind) = cache.get(&account_id) {
        return Ok(*kind);
    }
    let kind = db.party_kind_of(account_id).await?;
    cache.insert(account_id, kind);
    Ok(kind)
}

fn statement_lines(trade: &Trade) -> [StatementLine; 2] {
    [
        StatementLine {
            account_id: trade.buyer_account_id,
            trade_id: trade.id,
            role: StatementRole::Buyer,
            quote_amount: trade.quote_amount,
            fee_amount: trade.buyer_fee,
            vat_amount: trade.buyer_vat,
            tax_amount: 0,
            fee_schedule_id: trade.fee_schedule_id,
        },
        StatementLine {
            account_id: trade.seller_account_id,
            trade_id: trade.id,
            role: StatementRole::Seller,
            quote_amount: trade.quote_amount,
            fee_amount: trade.seller_fee,
            vat_amount: trade.seller_vat,
            tax_amount: trade.tax_amount,
            fee_schedule_id: trade.fee_schedule_id,
        },
    ]
}

async fn record_fill_tax(
    tx: &mut Transaction<'_, Postgres>,
    base_ticker: &str,
    fill: &FillPlan,
) -> Result<(), ExchangeError> {
    let trade = &fill.trade;
    for line in statement_lines(trade) {
        Db::insert_statement_line_tx(tx, &line).await?;
    }
    if let Some(withholding) = &fill.tax.withholding {
        Db::insert_tax_withholding_tx(tx, withholding).await?;
    }
    if let Some(size) = fill.tax.lot_size {
        Db::open_tax_lot_tx(
            tx,
            trade.buyer_account_id,
            base_ticker,
            trade.id,
            size,
            trade.quote_amount,
        )
        .await?;
    }
    if let Some(proceeds) = fill.tax.disposal_proceeds {
        Db::dispose_tax_lots_tx(
            tx,
            trade.seller_account_id,
            base_ticker,
            trade.id,
            trade.size,
            proceeds,
        )
        .await?;
    }
    Ok(())
}

fn validate_order(
    order_type: OrderType,
    price: u128,
    size: u128,
    market: &Market,
) -> Result<(), ExchangeError> {
    if size == 0 || price == 0 {
        return Err(ExchangeError::InvalidParameter {
            message: "price and size must be greater than zero".to_string(),
        });
    }
    if !price.is_multiple_of(market.tick_size) {
        return Err(ExchangeError::InvalidParameter {
            message: format!(
                "price {price} is not a multiple of tick {}",
                market.tick_size
            ),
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

fn books(house: bool) -> (LedgerAccount, LedgerAccount) {
    if house {
        (LedgerAccount::House, LedgerAccount::HouseLocked)
    } else {
        (LedgerAccount::ClientAvailable, LedgerAccount::ClientLocked)
    }
}

fn push_lock(
    lines: &mut Vec<LedgerLine>,
    account_id: Uuid,
    token: &str,
    amount: u128,
    house: bool,
) {
    if amount == 0 {
        return;
    }
    let (available, locked) = books(house);
    lines.push(LedgerLine::debit(
        available,
        Some(account_id),
        token,
        amount,
    ));
    lines.push(LedgerLine::credit(locked, Some(account_id), token, amount));
}

fn push_unlock(
    lines: &mut Vec<LedgerLine>,
    account_id: Uuid,
    token: &str,
    amount: u128,
    house: bool,
) {
    if amount == 0 {
        return;
    }
    let (available, locked) = books(house);
    lines.push(LedgerLine::debit(locked, Some(account_id), token, amount));
    lines.push(LedgerLine::credit(
        available,
        Some(account_id),
        token,
        amount,
    ));
}

/// Base side of a slice. With `buyer_vat = 0` this is phase A's shape; VAT adds a separate
/// seller-locked to `fee` pair so the three credits still sum to `fill`.
fn push_base_fill(
    lines: &mut Vec<LedgerLine>,
    trade_id: Uuid,
    seller: Uuid,
    buyer: Uuid,
    token: &str,
    fill: u128,
    amounts: &FillAmounts,
    seller_house: bool,
    buyer_house: bool,
) {
    if fill == 0 {
        return;
    }
    let FillAmounts {
        buyer_fee,
        buyer_vat,
        buyer_receives,
        ..
    } = *amounts;
    let (_, seller_locked) = books(seller_house);
    let (buyer_available, _) = books(buyer_house);
    lines.push(
        LedgerLine::debit(seller_locked, Some(seller), token, fill - buyer_vat)
            .with_trade(trade_id),
    );
    if buyer_receives > 0 {
        lines.push(
            LedgerLine::credit(buyer_available, Some(buyer), token, buyer_receives)
                .with_trade(trade_id),
        );
    }
    if buyer_fee > 0 {
        lines.push(
            LedgerLine::credit(LedgerAccount::Fee, None, token, buyer_fee).with_trade(trade_id),
        );
    }
    if buyer_vat > 0 {
        lines.push(
            LedgerLine::debit(seller_locked, Some(seller), token, buyer_vat)
                .with_trade(trade_id)
                .with_code(codes::FEE_VAT),
        );
        lines.push(
            LedgerLine::credit(LedgerAccount::Fee, None, token, buyer_vat)
                .with_trade(trade_id)
                .with_code(codes::FEE_VAT),
        );
    }
}

/// Quote side of a slice (spec B §10.3). With `seller_vat = 0` and `tax = 0` this is phase A's
/// shape. VAT and tax each add a buyer-locked debit paired with its `fee` or `tax` credit.
fn push_quote_fill(
    lines: &mut Vec<LedgerLine>,
    trade_id: Uuid,
    buyer: Uuid,
    seller: Uuid,
    token: &str,
    release: u128,
    amounts: &FillAmounts,
    buyer_house: bool,
    seller_house: bool,
) {
    if release == 0 {
        return;
    }
    let FillAmounts {
        pay,
        seller_fee,
        seller_vat,
        tax,
        seller_net,
        ..
    } = *amounts;
    let (buyer_available, buyer_locked) = books(buyer_house);
    let (seller_available, _) = books(seller_house);
    let tagged = |line: LedgerLine, code: &'static str| line.with_trade(trade_id).with_code(code);
    lines.push(tagged(
        LedgerLine::debit(buyer_locked, Some(buyer), token, release - seller_vat - tax),
        codes::TRADE_QUOTE,
    ));
    let refund = release - pay;
    if refund > 0 {
        lines.push(tagged(
            LedgerLine::credit(buyer_available, Some(buyer), token, refund),
            codes::TRADE_QUOTE_SURPLUS,
        ));
    }
    if seller_net > 0 {
        lines.push(tagged(
            LedgerLine::credit(seller_available, Some(seller), token, seller_net),
            codes::TRADE_QUOTE,
        ));
    }
    if seller_fee > 0 {
        lines.push(tagged(
            LedgerLine::credit(LedgerAccount::Fee, None, token, seller_fee),
            codes::TRADE_QUOTE_FEE,
        ));
    }
    if seller_vat > 0 {
        lines.push(tagged(
            LedgerLine::debit(buyer_locked, Some(buyer), token, seller_vat),
            codes::FEE_VAT,
        ));
        lines.push(tagged(
            LedgerLine::credit(LedgerAccount::Fee, None, token, seller_vat),
            codes::FEE_VAT,
        ));
    }
    if tax > 0 {
        lines.push(tagged(
            LedgerLine::debit(buyer_locked, Some(buyer), token, tax),
            codes::TAX_WITHHOLDING,
        ));
        lines.push(tagged(
            LedgerLine::credit(LedgerAccount::Tax, None, token, tax),
            codes::TAX_WITHHOLDING,
        ));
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

fn finish_place(
    response_tx: Option<EngineReply<OrderPlaced>>,
    outcome: Result<StoredOutcome, ExchangeError>,
) -> Option<Observe> {
    finish(response_tx, outcome, |body| {
        serde_json::from_value(body.clone())
            .unwrap_or_else(|error| panic!("stored place {error}: {body}"))
    })
}

fn finish_cancel(
    response_tx: Option<EngineReply<OrderCancelled>>,
    outcome: Result<StoredOutcome, ExchangeError>,
) -> Option<Observe> {
    finish(response_tx, outcome, |body| {
        serde_json::from_value(body).unwrap_or(OrderCancelled {
            order_id: String::new(),
        })
    })
}

fn finish_cancel_all(
    response_tx: Option<EngineReply<OrdersCancelled>>,
    outcome: Result<StoredOutcome, ExchangeError>,
) -> Option<Observe> {
    finish(response_tx, outcome, |body| {
        serde_json::from_value(body).unwrap_or(OrdersCancelled {
            cancelled_order_ids: Vec::new(),
            count: 0,
        })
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
            let message = stored
                .body
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("rejected")
                .to_string();
            let code = stored
                .body
                .get("code")
                .and_then(|v| v.as_str())
                .unwrap_or("INVALID_PARAMETER")
                .to_string();
            reply(
                response_tx,
                Err(ExchangeError::StoredFailure { message, code }),
            );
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
            | ExchangeError::RelatedParty
            | ExchangeError::TaxExceedsProceeds
            | ExchangeError::FeeScheduleMissing
            | ExchangeError::HouseLimit
            | ExchangeError::PilotClosed
            | ExchangeError::HouseHalted
            | ExchangeError::PoolMismatch
    )
}

impl EngineCore {
    async fn remember_house(
        &self,
        cache: &mut HashMap<Uuid, bool>,
        account_id: Uuid,
    ) -> Result<bool, ExchangeError> {
        if let Some(house) = cache.get(&account_id) {
            return Ok(*house);
        }
        let house = self.db.get_account(account_id).await?.kind == "house";
        cache.insert(account_id, house);
        Ok(house)
    }

    /// House rate and missing-limit refusals happen before `received`. `max_atoms` is checked
    /// inside the ledger transaction.
    async fn gate_house_entry(
        &self,
        account_id: Uuid,
        market: &Market,
        side: Side,
    ) -> Result<(), ExchangeError> {
        let account = self.db.get_account(account_id).await?;
        if account.kind != "house" {
            return Ok(());
        }
        let row = sqlx::query(
            "SELECT pilot_open, house_trading_halted FROM venue_controls WHERE venue_id = $1",
        )
        .bind(crate::venue::id())
        .fetch_optional(&self.db.postgres)
        .await?;
        let Some(row) = row else {
            return Err(ExchangeError::PilotClosed);
        };
        if !row.get::<bool, _>("pilot_open") {
            return Err(ExchangeError::PilotClosed);
        }
        if row.get::<bool, _>("house_trading_halted") {
            return Err(ExchangeError::HouseHalted);
        }
        let token = match side {
            Side::Buy => &market.quote_ticker,
            Side::Sell => &market.base_ticker,
        };
        let limit: Option<(i32, String)> = sqlx::query_as(
            r#"
            SELECT orders_per_second, max_atoms::text
            FROM house_limits
            WHERE venue_id = $1 AND token_ticker = $2 AND effective_at <= CURRENT_TIMESTAMP
            ORDER BY effective_at DESC
            LIMIT 1
            "#,
        )
        .bind(crate::venue::id())
        .bind(token)
        .fetch_optional(&self.db.postgres)
        .await?;
        let Some((per_second, _)) = limit else {
            return Err(ExchangeError::HouseLimit);
        };
        let count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)::bigint FROM engine_events
            WHERE account_id = $1 AND kind = 'place' AND state = 'received'
              AND created_at >= date_trunc('second', CURRENT_TIMESTAMP)
            "#,
        )
        .bind(account_id)
        .fetch_one(&self.db.postgres)
        .await?;
        if count >= i64::from(per_second) {
            return Err(ExchangeError::HouseLimit);
        }
        Ok(())
    }

    async fn guard_house_cap(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        account_id: Uuid,
        token: &str,
        add: u128,
    ) -> Result<(), ExchangeError> {
        let house: bool = sqlx::query_scalar("SELECT kind = 'house' FROM accounts WHERE id = $1")
            .bind(account_id)
            .fetch_one(&mut **tx)
            .await?;
        if !house || add == 0 {
            return Ok(());
        }
        let max: Option<String> = sqlx::query_scalar(
            r#"
            SELECT max_atoms::text FROM house_limits
            WHERE venue_id = $1 AND token_ticker = $2 AND effective_at <= CURRENT_TIMESTAMP
            ORDER BY effective_at DESC
            LIMIT 1
            "#,
        )
        .bind(crate::venue::id())
        .bind(token)
        .fetch_optional(&mut **tx)
        .await?;
        let Some(max) = max else {
            return Err(ExchangeError::HouseLimit);
        };
        let max: u128 = max.parse().unwrap_or(0);
        let balance = crate::db::ledger::lock_balance_projection(tx, account_id, token).await?;
        if balance
            .available
            .saturating_add(balance.locked)
            .saturating_add(add)
            > max
        {
            return Err(ExchangeError::HouseLimit);
        }
        Ok(())
    }
}

fn error_code(error: &ExchangeError) -> String {
    error.error_code()
}

fn error_status(error: &ExchangeError) -> u16 {
    error.status_code().as_u16()
}

#[cfg(test)]
mod tests {
    use super::dangling_command_id;
    use uuid::Uuid;

    #[test]
    fn dangling_row_parses_the_command_id() {
        let id = Uuid::new_v4();
        let row = format!("dangling_received {id} ");
        assert_eq!(dangling_command_id(&row), Some(id));
        assert_eq!(dangling_command_id("locked_reserve abc def"), None);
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
