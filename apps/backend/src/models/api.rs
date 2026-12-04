use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::domain::{OrderStatus, OrderType, Side, Token};

// ============================================================================
// REST API TYPES
// ============================================================================

#[derive(Serialize, ToSchema)]
pub struct ApiResponse {
    pub message: String,
    pub timestamp: u64,
}

/// Response after successfully placing an order
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderPlaced {
    pub order: ApiOrder,
    pub trades: Vec<ApiTrade>,
}

/// Response after successfully cancelling an order
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrderCancelled {
    pub order_id: String, // UUID as string for OpenAPI compatibility
}

/// Response after successfully cancelling all orders
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OrdersCancelled {
    pub cancelled_order_ids: Vec<String>, // UUIDs as strings for OpenAPI compatibility
    pub count: usize,
}

// ============================================================================
// INFO API TYPES
// ============================================================================

/// Info request with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InfoRequest {
    TokenDetails { ticker: String },
    MarketDetails { market_id: String },
    AllMarkets,
    AllTokens,
}

/// Info response with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InfoResponse {
    TokenDetails { token: Token },
    MarketDetails { market: ApiMarket },
    AllMarkets { markets: Vec<ApiMarket> },
    AllTokens { tokens: Vec<Token> },
}

// ============================================================================
// USER API TYPES
// ============================================================================

/// User request with type discriminator. The owner is the authenticated account.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UserRequest {
    Orders {
        #[serde(default)]
        account_id: Option<Uuid>,
        market_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
    },
    Balances {
        #[serde(default)]
        account_id: Option<Uuid>,
    },
    Trades {
        #[serde(default)]
        account_id: Option<Uuid>,
        market_id: Option<String>,
        limit: Option<u32>,
    },
}

impl UserRequest {
    pub fn account_id(&self) -> Option<Uuid> {
        match self {
            UserRequest::Orders { account_id, .. }
            | UserRequest::Balances { account_id }
            | UserRequest::Trades { account_id, .. } => *account_id,
        }
    }
}

/// User response with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UserResponse {
    Orders { orders: Vec<ApiOrder> },
    Balances { balances: Vec<ApiBalance> },
    Trades { trades: Vec<ApiTrade> },
}

// ============================================================================
// TRADE API TYPES
// ============================================================================

/// Trade request with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TradeRequest {
    PlaceOrder {
        command_id: Uuid,
        market_id: String,
        side: Side,
        order_type: OrderType,
        price: String,
        size: String,
        #[serde(default)]
        account_id: Option<Uuid>,
        #[serde(default)]
        signing_address: Option<String>,
        #[serde(default)]
        nonce: Option<String>,
        #[serde(default)]
        issued_at: Option<i64>,
        #[serde(default)]
        signature: Option<String>,
    },
    CancelOrder {
        command_id: Uuid,
        order_id: String,
        #[serde(default)]
        account_id: Option<Uuid>,
        #[serde(default)]
        signing_address: Option<String>,
        #[serde(default)]
        nonce: Option<String>,
        #[serde(default)]
        issued_at: Option<i64>,
        #[serde(default)]
        signature: Option<String>,
    },
    CancelAllOrders {
        command_id: Uuid,
        market_id: Option<String>,
        #[serde(default)]
        account_id: Option<Uuid>,
        #[serde(default)]
        signing_address: Option<String>,
        #[serde(default)]
        nonce: Option<String>,
        #[serde(default)]
        issued_at: Option<i64>,
        #[serde(default)]
        signature: Option<String>,
    },
}

impl TradeRequest {
    pub fn command_id(&self) -> Uuid {
        match self {
            TradeRequest::PlaceOrder { command_id, .. }
            | TradeRequest::CancelOrder { command_id, .. }
            | TradeRequest::CancelAllOrders { command_id, .. } => *command_id,
        }
    }

    pub fn account_id(&self) -> Option<Uuid> {
        match self {
            TradeRequest::PlaceOrder { account_id, .. }
            | TradeRequest::CancelOrder { account_id, .. }
            | TradeRequest::CancelAllOrders { account_id, .. } => *account_id,
        }
    }

    pub fn signature_parts(&self) -> (Option<&str>, Option<&str>, Option<i64>, Option<&str>) {
        match self {
            TradeRequest::PlaceOrder {
                signing_address,
                nonce,
                issued_at,
                signature,
                ..
            }
            | TradeRequest::CancelOrder {
                signing_address,
                nonce,
                issued_at,
                signature,
                ..
            }
            | TradeRequest::CancelAllOrders {
                signing_address,
                nonce,
                issued_at,
                signature,
                ..
            } => (
                signing_address.as_deref(),
                nonce.as_deref(),
                *issued_at,
                signature.as_deref(),
            ),
        }
    }
}

/// Trade response with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TradeResponse {
    PlaceOrder {
        order: ApiOrder,
        trades: Vec<ApiTrade>,
    },
    CancelOrder {
        order_id: String,
    },
    CancelAllOrders {
        cancelled_order_ids: Vec<String>,
        count: usize,
    },
}

// ============================================================================
// DRIP API TYPES
// ============================================================================

/// Drip request with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DripRequest {
    Faucet {
        token_ticker: String,
        amount: String,
    },
}

/// Drip response with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DripResponse {
    Faucet {
        account_id: Uuid,
        token_ticker: String,
        amount: String,
        available: String,
        locked: String,
    },
}

// ============================================================================
// ADMIN API TYPES
// ============================================================================

/// Admin request with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AdminRequest {
    CreateToken {
        ticker: String,
        decimals: u8,
        name: String,
    },
    CreateMarket {
        base_ticker: String,
        quote_ticker: String,
        tick_size: String, // u128 as string
        lot_size: String,  // u128 as string
        min_size: String,  // u128 as string
        maker_fee_bps: i32,
        taker_fee_bps: i32,
        #[serde(default = "default_slippage")]
        max_slippage_bps: i32,
    },
    Faucet {
        signing_address: String,
        token_ticker: String,
        amount: String,
    },
    IssueSession {
        signing_address: String,
    },
}

fn default_slippage() -> i32 {
    500
}

/// Admin response with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AdminResponse {
    CreateToken {
        token: Token,
    },
    CreateMarket {
        market: ApiMarket,
    },
    Faucet {
        account_id: Uuid,
        token_ticker: String,
        amount: String,
        available: String,
    },
    IssueSession {
        token: String,
        account_id: Uuid,
        expires_at: DateTime<Utc>,
    },
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SessionRequest {
    pub signing_address: String,
    pub nonce: String,
    pub issued_at: i64,
    pub signature: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SessionResponse {
    pub token: String,
    pub account_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

// ============================================================================
// CANDLES API TYPES
// ============================================================================

/// Request for OHLCV candles
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CandlesRequest {
    pub market_id: String,
    pub interval: String, // 1m, 5m, 15m, 1h, 1d
    pub from: i64,        // Unix timestamp in seconds
    pub to: i64,          // Unix timestamp in seconds
    #[serde(default)]
    pub count_back: Option<usize>, // Limit results to N most recent bars before 'to'
}

/// OHLCV candle data
#[derive(Debug, Serialize, Deserialize, clickhouse::Row, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApiCandle {
    pub timestamp: u32,
    pub open: u128,
    pub high: u128,
    pub low: u128,
    pub close: u128,
    pub volume: u128,
}

/// Response containing candles
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CandlesResponse {
    pub candles: Vec<ApiCandle>,
}

// ============================================================================
// WEBSOCKET MESSAGE TYPES (Client → Server)
// ============================================================================

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Auth {
        token: String,
    },
    Subscribe {
        channel: SubscriptionChannel,
        #[serde(skip_serializing_if = "Option::is_none")]
        market_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        user_address: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
    },
    Unsubscribe {
        channel: SubscriptionChannel,
        #[serde(skip_serializing_if = "Option::is_none")]
        market_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        user_address: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
    },
    Ping,
}

/// Channel types for WebSocket subscriptions
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionChannel {
    Trades,
    Orderbook,
    UserFills,
    UserOrders,
    UserBalances,
}

// ============================================================================
// WEBSOCKET MESSAGE TYPES (Server → Client)
// ============================================================================

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    Authed {
        account_id: String,
    },
    // Subscription acknowledgments
    Subscribed {
        channel: SubscriptionChannel,
        #[serde(skip_serializing_if = "Option::is_none")]
        market_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
    },
    Unsubscribed {
        channel: SubscriptionChannel,
        #[serde(skip_serializing_if = "Option::is_none")]
        market_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
    },

    // Market-wide real-time data updates. No account identifiers.
    Trade {
        trade: TradeData,
    },
    Orderbook {
        orderbook: OrderbookData,
    },
    Candle {
        market_id: String,
        timestamp: i64,
        open: String,
        high: String,
        low: String,
        close: String,
        volume: String,
    },

    // User-specific real-time data updates
    UserFill {
        trade: PrivateTradeData,
    },
    UserOrder {
        order_id: String,
        status: String,
        filled_size: String,
    },
    UserBalance {
        account_id: String,
        token_ticker: String,
        available: String,
        locked: String,
        updated_at: i64,
    },

    // Connection management
    Error {
        message: String,
        code: String,
    },
    Pong,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct PriceLevel {
    pub price: String,
    pub size: String,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
pub struct OrderbookData {
    pub market_id: String,
    pub bids: Vec<PriceLevel>,
    pub asks: Vec<PriceLevel>,
}

/// Trade data for WebSocket messages (API layer with String fields)
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TradeData {
    pub id: String,
    pub market_id: String,
    pub buyer_order_id: String,
    pub seller_order_id: String,
    pub price: String,
    pub size: String,
    pub side: Side,
    pub timestamp: i64,
}

/// Private fill payload. The subscriber is one side of the trade.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PrivateTradeData {
    pub id: String,
    pub market_id: String,
    pub buyer_account_id: String,
    pub seller_account_id: String,
    pub buyer_order_id: String,
    pub seller_order_id: String,
    pub price: String,
    pub size: String,
    pub side: Side,
    pub timestamp: i64,
}

// ============================================================================
// API DTOs (for HTTP responses)
// ============================================================================

/// API representation of Market with String fields for JSON compatibility
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiMarket {
    pub id: String,
    pub base_ticker: String,
    pub quote_ticker: String,
    pub tick_size: String, // u128 as string
    pub lot_size: String,  // u128 as string
    pub min_size: String,  // u128 as string
    pub maker_fee_bps: i32,
    pub taker_fee_bps: i32,
    pub max_slippage_bps: i32,
}

/// API representation of Order with String fields for JSON compatibility
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiOrder {
    pub id: String, // UUID as string
    pub account_id: String,
    pub market_id: String,
    pub price: String, // u128 as string
    pub size: String,  // u128 as string
    pub side: Side,
    pub order_type: OrderType,
    pub status: OrderStatus,
    pub filled_size: String, // u128 as string
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// API representation of Trade with String fields for JSON compatibility
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiTrade {
    pub id: String,
    pub market_id: String,
    pub buyer_account_id: String,
    pub seller_account_id: String,
    pub buyer_order_id: String,
    pub seller_order_id: String,
    pub price: String,
    pub size: String,
    pub quote_amount: String,
    pub buyer_fee: String,
    pub seller_fee: String,
    pub side: super::domain::Side,
    pub timestamp: DateTime<Utc>,
}

/// API representation of Balance with String fields for JSON compatibility
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiBalance {
    pub account_id: String,
    pub token_ticker: String,
    pub available: String,
    pub locked: String,
    pub updated_at: DateTime<Utc>,
}

// Conversion implementations from domain to API types
impl From<super::domain::Market> for ApiMarket {
    fn from(m: super::domain::Market) -> Self {
        Self {
            id: m.id,
            base_ticker: m.base_ticker,
            quote_ticker: m.quote_ticker,
            tick_size: m.tick_size.to_string(),
            lot_size: m.lot_size.to_string(),
            min_size: m.min_size.to_string(),
            maker_fee_bps: m.maker_fee_bps,
            taker_fee_bps: m.taker_fee_bps,
            max_slippage_bps: m.max_slippage_bps,
        }
    }
}

impl From<super::domain::Order> for ApiOrder {
    fn from(o: super::domain::Order) -> Self {
        Self {
            id: o.id.to_string(),
            account_id: o.account_id.to_string(),
            market_id: o.market_id,
            price: o.price.to_string(),
            size: o.size.to_string(),
            side: o.side,
            order_type: o.order_type,
            status: o.status,
            filled_size: o.filled_size.to_string(),
            created_at: o.created_at,
            updated_at: o.updated_at,
        }
    }
}

impl From<super::domain::Trade> for ApiTrade {
    fn from(t: super::domain::Trade) -> Self {
        Self {
            id: t.id.to_string(),
            market_id: t.market_id,
            buyer_account_id: t.buyer_account_id.to_string(),
            seller_account_id: t.seller_account_id.to_string(),
            buyer_order_id: t.buyer_order_id.to_string(),
            seller_order_id: t.seller_order_id.to_string(),
            price: t.price.to_string(),
            size: t.size.to_string(),
            quote_amount: t.quote_amount.to_string(),
            buyer_fee: t.buyer_fee.to_string(),
            seller_fee: t.seller_fee.to_string(),
            side: t.side,
            timestamp: t.timestamp,
        }
    }
}

impl From<super::domain::Balance> for ApiBalance {
    fn from(b: super::domain::Balance) -> Self {
        Self {
            account_id: b.account_id.to_string(),
            token_ticker: b.token_ticker,
            available: b.available.to_string(),
            locked: b.locked.to_string(),
            updated_at: b.updated_at,
        }
    }
}

// Reverse conversions from API to domain types (for SDK)
impl TryFrom<ApiMarket> for super::domain::Market {
    type Error = std::num::ParseIntError;

    fn try_from(m: ApiMarket) -> Result<Self, Self::Error> {
        Ok(Self {
            id: m.id,
            base_ticker: m.base_ticker,
            quote_ticker: m.quote_ticker,
            tick_size: m.tick_size.parse()?,
            lot_size: m.lot_size.parse()?,
            min_size: m.min_size.parse()?,
            maker_fee_bps: m.maker_fee_bps,
            taker_fee_bps: m.taker_fee_bps,
            max_slippage_bps: m.max_slippage_bps,
        })
    }
}

impl TryFrom<ApiOrder> for super::domain::Order {
    type Error = Box<dyn std::error::Error>;

    fn try_from(o: ApiOrder) -> Result<Self, Self::Error> {
        let price = o.price.parse()?;
        Ok(Self {
            id: Uuid::parse_str(&o.id)?,
            account_id: Uuid::parse_str(&o.account_id)?,
            command_id: Uuid::nil(),
            market_id: o.market_id,
            price,
            size: o.size.parse()?,
            side: o.side,
            order_type: o.order_type,
            status: o.status,
            filled_size: o.filled_size.parse()?,
            created_at: o.created_at,
            updated_at: o.updated_at,
            quote_locked: 0,
            lock_price: price,
        })
    }
}

impl TryFrom<ApiTrade> for super::domain::Trade {
    type Error = Box<dyn std::error::Error>;

    fn try_from(t: ApiTrade) -> Result<Self, Self::Error> {
        Ok(Self {
            id: Uuid::parse_str(&t.id)?,
            market_id: t.market_id,
            buyer_account_id: Uuid::parse_str(&t.buyer_account_id)?,
            seller_account_id: Uuid::parse_str(&t.seller_account_id)?,
            buyer_order_id: Uuid::parse_str(&t.buyer_order_id)?,
            seller_order_id: Uuid::parse_str(&t.seller_order_id)?,
            price: t.price.parse()?,
            size: t.size.parse()?,
            quote_amount: t.quote_amount.parse()?,
            buyer_fee: t.buyer_fee.parse()?,
            seller_fee: t.seller_fee.parse()?,
            maker_fee_bps_applied: 0,
            taker_fee_bps_applied: 0,
            side: t.side,
            timestamp: t.timestamp,
        })
    }
}

impl TryFrom<ApiBalance> for super::domain::Balance {
    type Error = Box<dyn std::error::Error>;

    fn try_from(b: ApiBalance) -> Result<Self, Self::Error> {
        Ok(Self {
            account_id: Uuid::parse_str(&b.account_id)?,
            token_ticker: b.token_ticker,
            available: b.available.parse()?,
            locked: b.locked.parse()?,
            updated_at: b.updated_at,
        })
    }
}
