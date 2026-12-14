use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use std::collections::BTreeMap;

use super::domain::{
    AccountStatus, InvestorScope, MarketStatus, OrderStatus, OrderType, PartyKind, Side, Token,
};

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
    Statement {
        #[serde(default)]
        account_id: Option<Uuid>,
        limit: Option<u32>,
    },
}

impl UserRequest {
    pub fn account_id(&self) -> Option<Uuid> {
        match self {
            UserRequest::Orders { account_id, .. }
            | UserRequest::Balances { account_id }
            | UserRequest::Trades { account_id, .. }
            | UserRequest::Statement { account_id, .. } => *account_id,
        }
    }
}

/// One statement line of the authenticated account.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiStatementLine {
    pub trade_id: String,
    pub role: String,
    pub quote_amount: String,
    pub fee_amount: String,
    pub vat_amount: String,
    pub tax_amount: String,
    pub fee_schedule_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// User response with type discriminator
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UserResponse {
    Orders { orders: Vec<ApiOrder> },
    Balances { balances: Vec<ApiBalance> },
    Trades { trades: Vec<ApiTrade> },
    Statement { lines: Vec<ApiStatementLine> },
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
        /// Required on venue `vn`. Defaults to `any_verified` on `internal`.
        #[serde(default)]
        investor_scope: Option<InvestorScope>,
    },
    Faucet {
        signing_address: String,
        token_ticker: String,
        amount: String,
    },
    IssueSession {
        signing_address: String,
    },
    /// Test chain: one source reports one output in one block. Calls `custody::sim::sim_observe`.
    SimObserve {
        source: String,
        token_ticker: String,
        tx_hash: String,
        #[serde(default)]
        output_index: i32,
        address: String,
        #[serde(default)]
        memo: Option<String>,
        amount: String,
        block_height: i32,
        block_hash: String,
        tip_height: i32,
    },
    /// Test chain: one source replaces its block at `height` and every block above it.
    SimReorg {
        source: String,
        token_ticker: String,
        height: i32,
        block_hash: String,
    },
    /// Scripted bank feed: one normalized statement line. Calls `fiat::sim_statement`.
    SimStatement {
        purpose: String,
        bank_ref: String,
        /// Signed integer string. Positive is money in.
        amount: String,
        narrative: String,
        #[serde(default)]
        counterparty_account: Option<String>,
        #[serde(default)]
        counterparty_name: Option<String>,
        #[serde(default)]
        reported_balance: Option<String>,
        /// `settled` or `rejected` for a payment the bank reports on.
        #[serde(default)]
        outcome: Option<String>,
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
    SimObserve {
        observation_id: i64,
    },
    SimReorg {
        blocks_replaced: i64,
    },
    SimStatement {
        statement_line_id: Option<Uuid>,
        status: String,
    },
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SessionRequest {
    pub signing_address: String,
    pub nonce: String,
    pub issued_at: i64,
    pub signature: String,
    /// Present on `exchange.session.v2`. Omitted on the internal book.
    #[serde(default)]
    pub venue_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SessionResponse {
    pub token: String,
    pub account_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

/// Public WebAuthn creation options. `challenge` and `user_id` are base64url.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PasskeyRegisterOptions {
    pub challenge: String,
    pub rp_id: String,
    pub rp_name: String,
    pub user_id: String,
    pub user_name: String,
    pub timeout_ms: i64,
}

/// `navigator.credentials.create` result. Fields are base64url. No private key.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PasskeyRegisterRequest {
    pub credential_id: String,
    pub client_data_json: String,
    pub attestation_object: String,
}

/// Public WebAuthn request options. `challenge` is base64url.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PasskeyLoginOptions {
    pub challenge: String,
    pub rp_id: String,
    pub timeout_ms: i64,
}

/// `navigator.credentials.get` result. Fields are base64url.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PasskeyLoginRequest {
    pub credential_id: String,
    pub authenticator_data: String,
    pub client_data_json: String,
    pub signature: String,
}

/// Same bearer as [`SessionResponse`], plus the account label used by test tools.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PasskeySessionResponse {
    pub token: String,
    pub account_id: Uuid,
    pub expires_at: DateTime<Utc>,
    /// `passkey:` plus the hex user handle. Not an Ethereum signing key.
    pub signing_address: String,
}

// ============================================================================
// KYC API TYPES
// ============================================================================

/// Multipart body of `POST /api/kyc/documents`: one `kind` text part and one `file` part.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct KycDocumentUpload {
    /// `id_front`, `id_back`, `face`, `passport`, `registration` or `resolution`
    pub kind: String,
    /// JPEG, PNG or PDF, at most 8 MiB
    #[schema(value_type = String)]
    pub file: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct KycDocumentUploaded {
    pub document_id: Uuid,
    /// SHA-256 of the uploaded bytes, hex
    pub plaintext_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum KycIdKind {
    NationalId,
    Passport,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KycBeneficialOwner {
    pub full_name: String,
    pub id_kind: KycIdKind,
    pub id_number: String,
    /// Alpha-2. Required for `passport`; `national_id` implies `VN`.
    #[serde(default)]
    pub nationality: Option<String>,
}

/// Fields required per `party_kind` are listed in spec section 6.1. Fields that do not belong to
/// the declared kind are ignored and never stored.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KycApplicationRequest {
    pub party_kind: PartyKind,
    #[serde(default)]
    pub full_name: Option<String>,
    /// `YYYY-MM-DD`
    #[serde(default)]
    pub date_of_birth: Option<String>,
    /// Alpha-2
    #[serde(default)]
    pub nationality: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub national_id: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub passport_number: Option<String>,
    /// Alpha-2
    #[serde(default)]
    pub tax_residency: Option<String>,
    #[serde(default)]
    pub dedicated_account_ref: Option<String>,
    #[serde(default)]
    pub legal_name: Option<String>,
    #[serde(default)]
    pub registration_number: Option<String>,
    #[serde(default)]
    pub representative_name: Option<String>,
    #[serde(default)]
    pub representative_id: Option<String>,
    pub document_ids: Vec<Uuid>,
    /// Required, non-empty, for organizations. Must be empty for individuals.
    #[serde(default)]
    pub beneficial_owners: Vec<KycBeneficialOwner>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct KycApplicationSubmitted {
    pub application_id: Uuid,
    pub status: AccountStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiKycDocument {
    pub document_id: Uuid,
    pub kind: String,
    pub content_type: String,
    pub plaintext_sha256: String,
    pub byte_length: i32,
    pub created_at: DateTime<Utc>,
}

/// The caller's own record. Never contains document bytes.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct KycApplicationResponse {
    pub status: AccountStatus,
    pub party_kind: Option<PartyKind>,
    pub application_id: Option<Uuid>,
    pub submitted_at: Option<DateTime<Utc>>,
    /// `approved` or `rejected`; null while pending
    pub decision: Option<String>,
    pub decision_reason: Option<String>,
    /// Decrypted fields of the latest application
    pub fields: BTreeMap<String, String>,
    pub beneficial_owners: Vec<KycBeneficialOwner>,
    /// Documents attached to the latest application
    pub documents: Vec<ApiKycDocument>,
    /// Uploaded documents not yet attached to an application
    pub uploaded_documents: Vec<ApiKycDocument>,
}

// ============================================================================
// FEE AND PREVIEW API TYPES
// ============================================================================

#[derive(Debug, Default, Deserialize)]
pub struct FeesQuery {
    #[serde(default)]
    pub market_id: Option<String>,
}

/// A published fee schedule. Rates are integer basis points as strings.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiFeeSchedule {
    /// Null when an `internal` market has no schedule and charges its own columns.
    pub id: Option<String>,
    /// Null for a venue-wide schedule.
    pub market_id: Option<String>,
    pub maker_fee_bps: String,
    pub taker_fee_bps: String,
    pub vat_bps: String,
    pub announced_at: Option<DateTime<Utc>>,
    pub effective_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct FeesResponse {
    /// Schedule in force now. Null on `vn` when none is in force.
    pub current: Option<ApiFeeSchedule>,
    /// Announced schedules whose `effective_at` is still ahead.
    pub upcoming: Vec<ApiFeeSchedule>,
}

/// Same body as `place_order` without `command_id`. A signature covers the literal `preview`
/// in place of the command id.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PreviewRequest {
    pub market_id: String,
    pub side: Side,
    pub order_type: OrderType,
    pub price: String,
    pub size: String,
    #[serde(default)]
    pub account_id: Option<Uuid>,
    #[serde(default)]
    pub signing_address: Option<String>,
    #[serde(default)]
    pub nonce: Option<String>,
    #[serde(default)]
    pub issued_at: Option<i64>,
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApiTaxTreatment {
    Withholding,
    CostBasis,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PreviewBasis {
    /// `pay` at the limit price.
    Limit,
    /// `pay` at the market order's protection bound.
    Protection,
}

/// Estimate from the integer functions the matcher uses. The amount charged is fixed at match time.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PreviewResponse {
    pub quote_amount: String,
    pub fee_amount: String,
    /// Base token for a buy, quote token for a sell.
    pub fee_token: String,
    pub vat_amount: String,
    pub tax_amount: String,
    /// Seller's quote after fee, VAT and tax. Sell only.
    pub net_quote: Option<String>,
    pub fee_schedule_id: Option<String>,
    pub tax_treatment: ApiTaxTreatment,
    pub basis: PreviewBasis,
    /// Time of the book snapshot the fee side was chosen from.
    pub as_of: DateTime<Utc>,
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
    AuthApi {
        key_id: String,
        timestamp: i64,
        signature: String,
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
        #[serde(default, skip_serializing_if = "is_zero_i64")]
        market_seq: i64,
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
        #[serde(default, skip_serializing_if = "is_zero_i64")]
        market_seq: i64,
    },
    UserOrder {
        order_id: String,
        status: String,
        filled_size: String,
        #[serde(default, skip_serializing_if = "is_zero_i64")]
        market_seq: i64,
    },
    UserBalance {
        account_id: String,
        token_ticker: String,
        available: String,
        locked: String,
        #[serde(default = "zero_string")]
        withdrawing: String,
        updated_at: i64,
    },
    /// A deposit or withdrawal of the authenticated owner changed status. Never on a public channel.
    Transfer {
        transfer: TransferEvent,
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
    pub investor_scope: InvestorScope,
    pub status: MarketStatus,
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
    /// Integer string. Withdrawals broadcast and not yet final.
    #[serde(default = "zero_string")]
    pub withdrawing: String,
    pub updated_at: DateTime<Utc>,
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn zero_string() -> String {
    "0".to_string()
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
            investor_scope: m.investor_scope,
            status: m.status,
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
            withdrawing: b.withdrawing.to_string(),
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
            venue_id: crate::venue::id().to_string(),
            investor_scope: m.investor_scope,
            status: m.status,
            listing_notice_id: None,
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
            match_keys: Vec::new(),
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
            fee_schedule_id: None,
            buyer_vat: 0,
            seller_vat: 0,
            tax_amount: 0,
            tax_parameter_id: None,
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
            withdrawing: b.withdrawing.parse()?,
            updated_at: b.updated_at,
        })
    }
}

// ============================================================================
// TRANSFERS (phase C)
// ============================================================================

/// A deposit or withdrawal of the authenticated owner changed status. Private, never on a public channel.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, ToSchema)]
pub struct TransferEvent {
    /// `deposit` or `withdrawal`.
    pub kind: String,
    #[schemars(with = "String")]
    pub id: Uuid,
    pub token_ticker: String,
    /// Integer string, atoms.
    pub amount: String,
    pub status: String,
    #[serde(default)]
    pub tx_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DepositAddressRequest {
    pub token: String,
    /// Optional. Another account's id is refused with `FORBIDDEN`.
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DepositAddressResponse {
    pub token: String,
    pub address: String,
    /// Required in the transfer when the asset uses memos.
    pub memo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiDeposit {
    pub id: Uuid,
    pub token_ticker: String,
    /// Integer string, atoms.
    pub amount: String,
    /// `review`, `seen`, `held`, `credited` or `reversed`.
    pub status: String,
    pub tx_hash: String,
    pub output_index: i32,
    pub address: String,
    /// Smallest confirmation count among the agreeing sources; 0 when they do not agree.
    pub confirmations: i64,
    pub confirmations_credit: Option<i64>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DepositsResponse {
    pub deposits: Vec<ApiDeposit>,
}

/// Owner query. Another account's id is refused with `FORBIDDEN`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct OwnerQuery {
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

/// Beneficiary of a withdrawal. Required by `beneficiary_required` (spec C 11).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ApiBeneficiary {
    #[serde(default)]
    pub full_name: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    /// Chain withdrawals: must equal `destination`.
    #[serde(default)]
    pub wallet_address: Option<String>,
    /// VND withdrawals: must equal the destination account number.
    #[serde(default)]
    pub account_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WithdrawalPreviewRequest {
    pub token: String,
    /// Integer string, atoms.
    pub amount: String,
    #[serde(default)]
    pub destination: Option<String>,
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WithdrawalPreviewResponse {
    pub beneficiary_required: bool,
    /// `NO_VND_PRICE` when a rate or price mark is missing, which makes the beneficiary required.
    pub beneficiary_reason: Option<String>,
    /// Integer string. Absent without a price mark.
    pub value_vnd: Option<String>,
    /// `hot`, `warm` or `cold` for chain assets; absent for VND.
    pub tier: Option<String>,
    /// Always `venue`: the network fee is not taken from the amount.
    pub gas_payer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WithdrawalCreateRequest {
    pub command_id: Uuid,
    pub token: String,
    /// Integer string, atoms.
    pub amount: String,
    /// Chain address, or the bank account number for VND.
    pub destination: String,
    /// VND only, 1 to 140 characters.
    #[serde(default)]
    pub purpose: Option<String>,
    #[serde(default)]
    pub beneficiary: Option<ApiBeneficiary>,
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiWithdrawal {
    pub id: Uuid,
    pub command_id: Uuid,
    pub token_ticker: String,
    /// Integer string, atoms.
    pub amount: String,
    pub destination: String,
    pub status: String,
    pub tier: Option<String>,
    pub tx_hash: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct WithdrawalsResponse {
    pub withdrawals: Vec<ApiWithdrawal>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FiatReferenceResponse {
    /// `EX` and 10 Crockford characters. The transfer narrative must contain it.
    pub code: String,
    /// Digits of the venue `client` bank account the customer must pay into.
    pub account_number: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BankAccountLinkRequest {
    /// 6 to 20 digits after removing other characters.
    pub account_number: String,
    pub holder_name: String,
    pub bank_code: String,
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiBankAccount {
    pub id: Uuid,
    /// `linked` or `dedicated`.
    pub kind: String,
    pub bank_code: String,
    /// Last four digits only.
    pub last4: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BankAccountsResponse {
    pub accounts: Vec<ApiBankAccount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TransferPolicyQuery {
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TransferPolicyResponse {
    pub token: String,
    pub dust_atoms: String,
    pub min_withdrawal_atoms: String,
    pub confirmations_credit: i64,
    pub confirmations_final: i64,
    pub network_fee: String,
}
