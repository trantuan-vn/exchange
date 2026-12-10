//! Order-entry gates (phase B §7–8). Checked before `received` for a fresh command and again on replay.

use chrono::Utc;
use uuid::Uuid;

use crate::errors::ExchangeError;
use crate::models::domain::{
    Account, AccountStatus, InvestorClass, InvestorScope, Market, MarketStatus, Side,
};
use crate::venue;

use super::MatchingEngine;

/// Only `approved` accounts place orders. `restricted` with `close_only` is handled by
/// [`place_admission`], which knows the side.
pub fn place_status(account: &Account) -> Result<(), ExchangeError> {
    match account.status {
        AccountStatus::Approved => Ok(()),
        _ => Err(ExchangeError::AccountNotApproved),
    }
}

/// `restricted` without the flag never places. With the flag, only a sell enters the book.
pub fn place_admission(account: &Account, side: Side) -> Result<(), ExchangeError> {
    match (account.status, account.close_only, side) {
        (AccountStatus::Approved, _, _) => Ok(()),
        (AccountStatus::Restricted, true, Side::Sell) => Ok(()),
        (AccountStatus::Restricted, true, Side::Buy) => Err(ExchangeError::OrderNotClosing),
        _ => Err(ExchangeError::AccountNotApproved),
    }
}

/// `draft` never had an order to cancel. `in_review` and `closed` may not cancel.
/// `approved`, `restricted`, and `suspended` cancel their own open orders.
pub fn cancel_status(account: &Account) -> Result<(), ExchangeError> {
    match account.status {
        AccountStatus::Draft => Err(ExchangeError::OrderNotFound),
        AccountStatus::InReview | AccountStatus::Closed => Err(ExchangeError::AccountNotApproved),
        AccountStatus::Approved | AccountStatus::Restricted | AccountStatus::Suspended => Ok(()),
    }
}

/// The market belongs to this process venue and accepts new orders.
pub fn market_open(market: &Market) -> Result<(), ExchangeError> {
    if market.venue_id != venue::id() {
        return Err(ExchangeError::MarketNotFound {
            market_id: market.id.clone(),
        });
    }
    match market.status {
        MarketStatus::Trading => Ok(()),
        _ => Err(ExchangeError::MarketNotTrading),
    }
}

/// `any_verified` admits any approved account, including a party-less `internal` one with no class.
/// `foreign_only` admits only `investor_class = foreign`.
pub fn investor_scope(market: &Market, account: &Account) -> Result<(), ExchangeError> {
    match market.investor_scope {
        InvestorScope::AnyVerified => Ok(()),
        InvestorScope::ForeignOnly if account.investor_class == Some(InvestorClass::Foreign) => {
            Ok(())
        }
        InvestorScope::ForeignOnly => Err(ExchangeError::InvestorScope),
    }
}

/// `vn` needs the connection IP. `internal` keeps phase A's nullable IP.
pub fn client_ip(ip: Option<&str>) -> Result<(), ExchangeError> {
    if venue::is_vn() && ip.is_none_or(|ip| ip.trim().is_empty()) {
        return Err(ExchangeError::ClientIpRequired);
    }
    Ok(())
}

impl MatchingEngine {
    /// Account on this venue, or `Forbidden` when the id belongs to another venue or none.
    pub(super) async fn gate_account(&self, account_id: Uuid) -> Result<Account, ExchangeError> {
        match self.db.get_account(account_id).await {
            Ok(account) => Ok(account),
            Err(ExchangeError::Database(sqlx::Error::RowNotFound)) => Err(ExchangeError::Forbidden),
            Err(error) => Err(error),
        }
    }

    /// Account status, market venue and status, and investor scope for a place.
    pub(super) async fn gate_place(
        &self,
        account_id: Uuid,
        market_id: &str,
        side: Side,
    ) -> Result<(Account, Market), ExchangeError> {
        let account = self.gate_account(account_id).await?;
        place_admission(&account, side)?;
        let market = self.db.get_market(market_id).await?;
        market_open(&market)?;
        investor_scope(&market, &account)?;
        Ok((account, market))
    }

    /// `vn` refuses a place with no fee schedule in force. `internal` falls back to the market columns.
    pub(super) async fn gate_fee_schedule(&self, market: &Market) -> Result<(), ExchangeError> {
        if !venue::is_vn() {
            return Ok(());
        }
        match self
            .db
            .effective_fee_schedule(venue::id(), &market.id, Utc::now())
            .await?
        {
            Some(_) => Ok(()),
            None => Err(ExchangeError::FeeScheduleMissing),
        }
    }

    /// Advisory check before `received`: a fresh place that cannot be covered by `available` is
    /// refused without a journal row (WAL-2). The authoritative check is the locked projection row
    /// in the commit transaction. Market buys lock against the book and are left to the commit.
    pub(super) async fn gate_available(
        &self,
        account_id: Uuid,
        market: &Market,
        base_decimals: u8,
        side: crate::models::domain::Side,
        order_type: crate::models::domain::OrderType,
        price: u128,
        size: u128,
    ) -> Result<(), ExchangeError> {
        use crate::models::domain::{OrderType, Side};
        let (token, required) = match (side, order_type) {
            (Side::Buy, OrderType::Limit) => (
                market.quote_ticker.as_str(),
                super::math::quote_amount(price, size, base_decimals)?,
            ),
            (Side::Buy, OrderType::Market) => return Ok(()),
            (Side::Sell, _) => (market.base_ticker.as_str(), size),
        };
        let balance = self.db.get_balance(account_id, token).await?;
        if balance.available < required {
            return Err(ExchangeError::InsufficientBalance {
                token_ticker: token.to_string(),
                required,
            });
        }
        Ok(())
    }

    pub(super) async fn gate_cancel(&self, account_id: Uuid) -> Result<(), ExchangeError> {
        let account = self.gate_account(account_id).await?;
        cancel_status(&account)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(status: AccountStatus, investor_class: Option<InvestorClass>) -> Account {
        Account {
            id: Uuid::new_v4(),
            venue_id: venue::id().to_string(),
            signing_address: "0xabc".to_string(),
            created_at: Utc::now(),
            status,
            party_id: None,
            investor_class,
            close_only: false,
        }
    }

    fn market(scope: InvestorScope, status: MarketStatus) -> Market {
        Market {
            id: "BASE/QUOTE".to_string(),
            base_ticker: "BASE".to_string(),
            quote_ticker: "QUOTE".to_string(),
            tick_size: 1,
            lot_size: 1,
            min_size: 1,
            maker_fee_bps: 0,
            taker_fee_bps: 0,
            max_slippage_bps: 500,
            venue_id: venue::id().to_string(),
            investor_scope: scope,
            status,
            listing_notice_id: None,
        }
    }

    #[test]
    fn only_approved_places() {
        assert!(place_status(&account(AccountStatus::Approved, None)).is_ok());
        for status in [
            AccountStatus::Draft,
            AccountStatus::InReview,
            AccountStatus::Restricted,
            AccountStatus::Suspended,
            AccountStatus::Closed,
        ] {
            assert!(matches!(
                place_status(&account(status, None)),
                Err(ExchangeError::AccountNotApproved)
            ));
        }
    }

    #[test]
    fn cancel_follows_status_table() {
        assert!(matches!(
            cancel_status(&account(AccountStatus::Draft, None)),
            Err(ExchangeError::OrderNotFound)
        ));
        for status in [AccountStatus::InReview, AccountStatus::Closed] {
            assert!(matches!(
                cancel_status(&account(status, None)),
                Err(ExchangeError::AccountNotApproved)
            ));
        }
        for status in [
            AccountStatus::Approved,
            AccountStatus::Restricted,
            AccountStatus::Suspended,
        ] {
            assert!(cancel_status(&account(status, None)).is_ok());
        }
    }

    #[test]
    fn only_trading_markets_accept_orders() {
        assert!(market_open(&market(InvestorScope::AnyVerified, MarketStatus::Trading)).is_ok());
        for status in [
            MarketStatus::PendingNotice,
            MarketStatus::PostOnly,
            MarketStatus::Halt,
            MarketStatus::WithdrawOnly,
            MarketStatus::Delisted,
        ] {
            assert!(matches!(
                market_open(&market(InvestorScope::AnyVerified, status)),
                Err(ExchangeError::MarketNotTrading)
            ));
        }
        let mut other = market(InvestorScope::AnyVerified, MarketStatus::Trading);
        other.venue_id = "elsewhere".to_string();
        assert!(matches!(
            market_open(&other),
            Err(ExchangeError::MarketNotFound { .. })
        ));
    }

    #[test]
    fn foreign_only_needs_foreign_class() {
        let any = market(InvestorScope::AnyVerified, MarketStatus::Trading);
        let foreign_only = market(InvestorScope::ForeignOnly, MarketStatus::Trading);
        for class in [
            None,
            Some(InvestorClass::Domestic),
            Some(InvestorClass::Foreign),
        ] {
            assert!(investor_scope(&any, &account(AccountStatus::Approved, class)).is_ok());
        }
        assert!(investor_scope(
            &foreign_only,
            &account(AccountStatus::Approved, Some(InvestorClass::Foreign))
        )
        .is_ok());
        for class in [None, Some(InvestorClass::Domestic)] {
            assert!(matches!(
                investor_scope(&foreign_only, &account(AccountStatus::Approved, class)),
                Err(ExchangeError::InvestorScope)
            ));
        }
    }
}
