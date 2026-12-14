use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};
use std::str::FromStr;
use tokio::sync::oneshot;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::errors::ExchangeError;
use crate::models::api::{OrderCancelled, OrderPlaced, OrdersCancelled};
// ============================================================================
// ENUMS
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OrderType {
    Limit,
    Market,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Pending,
    Filled,
    PartiallyFilled,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountStatus {
    Draft,
    InReview,
    Approved,
    Restricted,
    Suspended,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartyKind {
    VnIndividual,
    ForeignIndividual,
    VnOrganization,
    ForeignOrganization,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InvestorClass {
    Domestic,
    Foreign,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum InvestorScope {
    #[default]
    AnyVerified,
    ForeignOnly,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MarketStatus {
    PendingNotice,
    #[default]
    Trading,
    PostOnly,
    Halt,
    WithdrawOnly,
    Delisted,
}

/// Who sent an order. Assigned by the server, never taken from the request body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSource {
    Ui,
    Api,
    HouseBot,
    UserBot,
}

/// `as_str`, `Display`, and `FromStr` matching the PostgreSQL enum labels.
macro_rules! pg_enum_strings {
    ($ty:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        impl $ty {
            pub fn as_str(self) -> &'static str {
                match self {
                    $($ty::$variant => $label,)+
                }
            }
        }

        impl Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $ty {
            type Err = String;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($label => Ok($ty::$variant),)+
                    _ => Err(format!(concat!("Invalid ", stringify!($ty), ": {}"), s)),
                }
            }
        }
    };
}

pg_enum_strings!(AccountStatus {
    Draft => "draft",
    InReview => "in_review",
    Approved => "approved",
    Restricted => "restricted",
    Suspended => "suspended",
    Closed => "closed",
});

pg_enum_strings!(PartyKind {
    VnIndividual => "vn_individual",
    ForeignIndividual => "foreign_individual",
    VnOrganization => "vn_organization",
    ForeignOrganization => "foreign_organization",
});

pg_enum_strings!(InvestorClass {
    Domestic => "domestic",
    Foreign => "foreign",
});

pg_enum_strings!(InvestorScope {
    AnyVerified => "any_verified",
    ForeignOnly => "foreign_only",
});

pg_enum_strings!(OrderSource {
    Ui => "ui",
    Api => "api",
    HouseBot => "house_bot",
    UserBot => "user_bot",
});

pg_enum_strings!(MarketStatus {
    PendingNotice => "pending_notice",
    Trading => "trading",
    PostOnly => "post_only",
    Halt => "halt",
    WithdrawOnly => "withdraw_only",
    Delisted => "delisted",
});

// ============================================================================
// ENUM STRING CONVERSIONS
// ============================================================================

impl Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Side::Buy => "buy",
                Side::Sell => "sell",
            }
        )
    }
}

impl FromStr for Side {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "buy" => Ok(Side::Buy),
            "sell" => Ok(Side::Sell),
            _ => Err(format!("Invalid side: {}", s)),
        }
    }
}

impl Display for OrderType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                OrderType::Limit => "limit",
                OrderType::Market => "market",
            }
        )
    }
}

impl FromStr for OrderType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "limit" => Ok(OrderType::Limit),
            "market" => Ok(OrderType::Market),
            _ => Err(format!("Invalid order type: {}", s)),
        }
    }
}

impl Display for OrderStatus {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                OrderStatus::Pending => "pending",
                OrderStatus::Filled => "filled",
                OrderStatus::PartiallyFilled => "partially_filled",
                OrderStatus::Cancelled => "cancelled",
            }
        )
    }
}

impl FromStr for OrderStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "pending" => Ok(OrderStatus::Pending),
            "filled" => Ok(OrderStatus::Filled),
            "partially_filled" => Ok(OrderStatus::PartiallyFilled),
            "cancelled" => Ok(OrderStatus::Cancelled),
            _ => Err(format!("Invalid order status: {}", s)),
        }
    }
}

// ============================================================================
// DOMAIN TYPES
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Account {
    pub id: Uuid,
    pub venue_id: String,
    pub signing_address: String,
    pub created_at: DateTime<Utc>,
    pub status: AccountStatus,
    pub party_id: Option<Uuid>,
    pub investor_class: Option<InvestorClass>,
    /// Set only while `restricted`. A sell may enter; a buy is `ORDER_NOT_CLOSING`.
    #[serde(default)]
    pub close_only: bool,
    /// `house` is the single market-making account of the venue.
    #[serde(default = "customer_kind")]
    pub kind: String,
}

fn customer_kind() -> String {
    "customer".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Token {
    pub ticker: String,
    pub decimals: u8,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Market {
    pub id: String, // Generated as "base_ticker/quote_ticker"
    pub base_ticker: String,
    pub quote_ticker: String,
    pub tick_size: u128,       // Minimum price increment in quote atoms
    pub lot_size: u128,        // Minimum size increment in base atoms
    pub min_size: u128,        // Minimum order size in base atoms
    pub maker_fee_bps: i32,    // Maker fee in basis points (0-10000)
    pub taker_fee_bps: i32,    // Taker fee in basis points (0-10000)
    pub max_slippage_bps: i32, // Market-order price band
    pub venue_id: String,
    pub investor_scope: InvestorScope,
    pub status: MarketStatus,
    pub listing_notice_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Order {
    pub id: Uuid,
    pub account_id: Uuid,
    pub command_id: Uuid,
    pub market_id: String,
    pub price: u128,
    pub size: u128,
    pub side: Side,
    pub order_type: OrderType,
    pub status: OrderStatus,
    pub filled_size: u128,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Quote atoms still locked for a buy. Not stored in PostgreSQL.
    #[serde(default)]
    pub quote_locked: u128,
    /// Price used to compute the buy lock. Equals `price` for limit orders.
    #[serde(default)]
    pub lock_price: u128,
    /// `account_match_keys.owner_hmac` of the owner, copied when the order is received.
    /// Not stored on `orders`.
    #[serde(skip)]
    pub match_keys: Vec<Vec<u8>>,
}

impl Order {
    /// Same account, or the two accounts share a beneficial owner.
    pub fn related_to(&self, other: &Order) -> bool {
        self.account_id == other.account_id
            || self
                .match_keys
                .iter()
                .any(|key| other.match_keys.iter().any(|theirs| theirs == key))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Trade {
    pub id: Uuid,
    pub market_id: String,
    pub buyer_account_id: Uuid,
    pub seller_account_id: Uuid,
    pub buyer_order_id: Uuid,
    pub seller_order_id: Uuid,
    pub price: u128,
    pub size: u128,
    pub quote_amount: u128,
    pub buyer_fee: u128,
    pub seller_fee: u128,
    pub maker_fee_bps_applied: i32,
    pub taker_fee_bps_applied: i32,
    pub side: Side, // Taker's side (determines if trade is "buy" or "sell" on tape)
    pub timestamp: DateTime<Utc>,
    /// Null on `internal` when the rates came from the `markets` columns.
    #[serde(default)]
    pub fee_schedule_id: Option<Uuid>,
    /// Base atoms, VAT on `buyer_fee`.
    #[serde(default)]
    pub buyer_vat: u128,
    /// Quote atoms, VAT on `seller_fee`.
    #[serde(default)]
    pub seller_vat: u128,
    /// Quote atoms withheld from the seller on this slice.
    #[serde(default)]
    pub tax_amount: u128,
    #[serde(default)]
    pub tax_parameter_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Balance {
    pub account_id: Uuid,
    pub token_ticker: String,
    pub available: u128,
    pub locked: u128,
    /// Withdrawals broadcast and not yet final (`withdrawal_broadcast` of this owner).
    #[serde(default)]
    pub withdrawing: u128,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candle {
    pub market_id: String,
    pub timestamp: DateTime<Utc>,
    pub open: u128,
    pub high: u128,
    pub low: u128,
    pub close: u128,
    pub volume: u128,
}

// ============================================================================
// MATCHING ENGINE TYPES
// ============================================================================

/// Represents a match between two orders
#[derive(Debug, Clone)]
pub struct Match {
    pub maker_order: Order, // Full maker order for easy access
    pub price: u128,
    pub size: u128,
}

// ============================================================================
// ORDERBOOK TYPES
// ============================================================================

/// Represents a price level in the orderbook
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderbookLevel {
    pub price: u128,
    pub size: u128,
}

/// Snapshot of an orderbook at a point in time
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderbookSnapshot {
    pub market_id: String,
    pub bids: Vec<OrderbookLevel>, // Sorted by price descending (highest first)
    pub asks: Vec<OrderbookLevel>, // Sorted by price ascending (lowest first)
    pub timestamp: DateTime<Utc>,
}

// ============================================================================
// ENGINE REQUEST/RESPONSE TYPES
// ============================================================================

pub type EngineReply<T> = oneshot::Sender<Result<T, ExchangeError>>;

/// Business fields of a command, compared for idempotency. Not raw JSON bytes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CommandBody {
    Place {
        market_id: String,
        side: Side,
        order_type: OrderType,
        price: String,
        size: String,
    },
    Cancel {
        order_id: String,
    },
    CancelAll {
        market_id: Option<String>,
    },
}

pub struct PlaceCommand {
    pub command_id: Uuid,
    pub account_id: Uuid,
    pub order_id: Uuid,
    pub market_id: String,
    pub side: Side,
    pub order_type: OrderType,
    pub price: u128,
    pub size: u128,
    pub request: CommandBody,
    pub ip: Option<String>,
    pub device_id: Option<Uuid>,
    pub source: Option<OrderSource>,
    pub response_tx: Option<EngineReply<OrderPlaced>>,
}

pub struct CancelCommand {
    pub command_id: Uuid,
    pub account_id: Uuid,
    pub order_id: Uuid,
    pub request: CommandBody,
    pub ip: Option<String>,
    pub device_id: Option<Uuid>,
    pub response_tx: Option<EngineReply<OrderCancelled>>,
}

pub struct CancelAllCommand {
    pub command_id: Uuid,
    pub account_id: Uuid,
    pub market_id: Option<String>,
    pub request: CommandBody,
    pub ip: Option<String>,
    pub device_id: Option<Uuid>,
    pub response_tx: Option<EngineReply<OrdersCancelled>>,
}

/// Provenance written to `engine_events` and, for placed orders, to `orders`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandOrigin {
    pub ip: Option<String>,
    pub device_id: Option<Uuid>,
    pub source: Option<OrderSource>,
}

/// Requests sent from REST API to matching engine.
pub enum EngineRequest {
    Place(PlaceCommand),
    Cancel(CancelCommand),
    CancelAll(CancelAllCommand),
    /// Drop resting orders already cancelled in the database. Not a customer command.
    DropResting {
        market_id: String,
        order_ids: Vec<Uuid>,
    },
}

impl EngineRequest {
    pub fn account_id(&self) -> Uuid {
        match self {
            EngineRequest::Place(command) => command.account_id,
            EngineRequest::Cancel(command) => command.account_id,
            EngineRequest::CancelAll(command) => command.account_id,
            EngineRequest::DropResting { .. } => Uuid::nil(),
        }
    }

    pub fn command_id(&self) -> Option<Uuid> {
        match self {
            EngineRequest::Place(command) => Some(command.command_id),
            EngineRequest::Cancel(command) => Some(command.command_id),
            EngineRequest::CancelAll(command) => Some(command.command_id),
            EngineRequest::DropResting { .. } => None,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            EngineRequest::Place(_) => "place",
            EngineRequest::Cancel(_) => "cancel",
            EngineRequest::CancelAll(_) => "cancel_all",
            EngineRequest::DropResting { .. } => "drop_resting",
        }
    }

    pub fn is_cancel(&self) -> bool {
        !matches!(self, EngineRequest::Place(_))
    }

    /// Market label for queue metrics. Cancels that do not name a market stay `unscoped`.
    /// No account id is included.
    pub fn market_label(&self) -> &str {
        match self {
            EngineRequest::Place(command) => command.market_id.as_str(),
            EngineRequest::CancelAll(command) => command.market_id.as_deref().unwrap_or("unscoped"),
            EngineRequest::DropResting { market_id, .. } if !market_id.is_empty() => market_id,
            EngineRequest::Cancel(_) | EngineRequest::DropResting { .. } => "unscoped",
        }
    }

    /// Refuse the command before it enters a market queue. Nothing is journaled.
    pub fn fail(self, error: ExchangeError) {
        match self {
            EngineRequest::Place(command) => {
                if let Some(response_tx) = command.response_tx {
                    let _ = response_tx.send(Err(error));
                }
            }
            EngineRequest::Cancel(command) => {
                if let Some(response_tx) = command.response_tx {
                    let _ = response_tx.send(Err(error));
                }
            }
            EngineRequest::CancelAll(command) => {
                if let Some(response_tx) = command.response_tx {
                    let _ = response_tx.send(Err(error));
                }
            }
            EngineRequest::DropResting { .. } => {}
        }
    }
}

/// Events broadcast from matching engine to WebSocket clients
/// These are asynchronous notifications that don't require a response
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    TradeExecuted {
        trade: Trade,
        market_seq: i64,
    },
    OrderPlaced {
        order: Order,
        market_seq: i64,
    },
    OrderCancelled {
        order_id: Uuid,
        account_id: Uuid,
        market_seq: i64,
    },
    BalanceUpdated {
        balance: Balance,
    },
    OrderbookSnapshot {
        orderbook: OrderbookSnapshot,
    },
    /// A deposit or withdrawal changed status. Sent only to sockets authenticated as `account_id`.
    TransferUpdated {
        account_id: Uuid,
        transfer: crate::models::api::TransferEvent,
    },
}

// ============================================================================
// SUBSCRIPTION TYPES
// ============================================================================

/// Represents what real-time data a WebSocket client wants to receive
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub enum Subscription {
    Trades { market_id: String },
    Orderbook { market_id: String },
    Candles { market_id: String },
    UserFills { account_id: Uuid },
    UserOrders { account_id: Uuid },
    UserBalances { account_id: Uuid },
}

impl Subscription {
    /// Public channels come from the message. Private channels bind to the authenticated account.
    pub fn from_channel(
        channel: crate::models::api::SubscriptionChannel,
        market_id: Option<&str>,
        account_id: Option<Uuid>,
    ) -> Option<Self> {
        use crate::models::api::SubscriptionChannel;
        match channel {
            SubscriptionChannel::Trades => market_id.map(|id| Subscription::Trades {
                market_id: id.to_string(),
            }),
            SubscriptionChannel::Orderbook => market_id.map(|id| Subscription::Orderbook {
                market_id: id.to_string(),
            }),
            SubscriptionChannel::UserFills => {
                account_id.map(|account_id| Subscription::UserFills { account_id })
            }
            SubscriptionChannel::UserOrders => {
                account_id.map(|account_id| Subscription::UserOrders { account_id })
            }
            SubscriptionChannel::UserBalances => {
                account_id.map(|account_id| Subscription::UserBalances { account_id })
            }
        }
    }
}
