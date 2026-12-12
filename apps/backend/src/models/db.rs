use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use clickhouse::Row;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::domain::{
    Account, AccountStatus, Balance, InvestorScope, Market, MarketStatus, Order, Side, Token, Trade,
};
use crate::utils::BigDecimalExt;

// ============================================================================
// DATABASE ROW TYPES
// ============================================================================

#[derive(Debug, Clone, FromRow)]
pub struct AccountRow {
    pub id: Uuid,
    pub venue_id: String,
    pub signing_address: String,
    pub created_at: DateTime<Utc>,
    pub status: String, // 'account_status' selected as TEXT
    pub party_id: Option<Uuid>,
    pub investor_class: Option<String>, // 'investor_class' selected as TEXT
    pub close_only: bool,
    pub kind: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct KycDocumentRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub application_id: Option<Uuid>,
    pub kind: String,
    pub content_type: String,
    pub plaintext_sha256: Vec<u8>,
    pub sealed_sha256: Vec<u8>,
    pub byte_length: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct KycApplicationRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub party_id: Uuid,
    pub party_kind: String, // 'party_kind' selected as TEXT
    pub submitted_at: DateTime<Utc>,
    pub decision: Option<String>,
    pub decision_reason: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct PartyAttributeRow {
    pub field: String,
    pub ciphertext: Vec<u8>,
}

#[derive(Debug, Clone, FromRow)]
pub struct BeneficialOwnerRow {
    pub name_ciphertext: Vec<u8>,
    pub id_ciphertext: Vec<u8>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ScreeningResultRow {
    pub id: Uuid,
    pub application_id: Uuid,
    pub at: DateTime<Utc>,
    pub list_name: String,
    pub list_version: String,
    pub outcome: String, // 'screening_outcome' selected as TEXT
    pub decided_by: Uuid,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct TokenRow {
    pub ticker: String,
    pub decimals: i32,
    pub name: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct MarketRow {
    pub id: String,
    pub base_ticker: String,
    pub quote_ticker: String,
    pub tick_size: BigDecimal,
    pub lot_size: BigDecimal,
    pub min_size: BigDecimal,
    pub maker_fee_bps: i32,
    pub taker_fee_bps: i32,
    pub max_slippage_bps: i32,
    pub venue_id: String,
    pub investor_scope: String, // 'investor_scope' selected as TEXT
    pub status: String,         // 'market_status' selected as TEXT
    pub listing_notice_id: Option<Uuid>,
}

#[derive(Debug, Clone, FromRow)]
pub struct OrderRow {
    pub id: Uuid,
    pub account_id: Uuid,
    pub command_id: Uuid,
    pub market_id: String,
    pub price: BigDecimal,
    pub size: BigDecimal,
    pub side: String, // Custom type 'side' in DB, stored as TEXT
    #[sqlx(rename = "type")]
    pub order_type: String, // Custom type 'order_type' in DB
    pub status: String, // Custom type 'order_status' in DB
    pub filled_size: BigDecimal,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct TradeRow {
    pub id: Uuid,
    pub market_id: String,
    pub buyer_account_id: Uuid,
    pub seller_account_id: Uuid,
    pub buyer_order_id: Uuid,
    pub seller_order_id: Uuid,
    pub price: BigDecimal,
    pub size: BigDecimal,
    pub quote_amount: BigDecimal,
    pub buyer_fee: BigDecimal,
    pub seller_fee: BigDecimal,
    pub maker_fee_bps_applied: i32,
    pub taker_fee_bps_applied: i32,
    pub side: String,
    pub timestamp: DateTime<Utc>,
    #[sqlx(default)]
    pub fee_schedule_id: Option<Uuid>,
    #[sqlx(default)]
    pub buyer_vat: BigDecimal,
    #[sqlx(default)]
    pub seller_vat: BigDecimal,
    #[sqlx(default)]
    pub tax_amount: BigDecimal,
    #[sqlx(default)]
    pub tax_parameter_id: Option<Uuid>,
}

#[derive(Debug, Clone, FromRow)]
pub struct BalanceRow {
    pub account_id: Uuid,
    pub token_ticker: String,
    pub available: BigDecimal,
    pub locked: BigDecimal,
    pub withdrawing: BigDecimal,
    pub updated_at: DateTime<Utc>,
}

// ClickHouse-specific row types (for tick data and candles)
#[derive(Debug, Clone, Row, Serialize, Deserialize)]
pub struct ClickHouseTradeRow {
    pub id: String, // UUID as string
    pub market_id: String,
    pub buyer_address: String,
    pub seller_address: String,
    pub buyer_order_id: String,  // UUID as string
    pub seller_order_id: String, // UUID as string
    pub price: u128,
    pub size: u128,
    pub side: String,   // "buy" or "sell"
    pub timestamp: u32, // Unix timestamp
}

// Used for querying aggregated candles from ClickHouse
// The candles table uses AggregatingMergeTree, so queries must use -Merge combinators
// to finalize the aggregate states into concrete values
#[derive(Debug, Clone, Row, Serialize, Deserialize)]
pub struct CandleRow {
    pub timestamp: u32, // ClickHouse DateTime as Unix timestamp (u32) - bucket start
    pub open: u128,
    pub high: u128,
    pub low: u128,
    pub close: u128,
    pub volume: u128,
}

// ============================================================================
// ROW TO DOMAIN TYPE CONVERSIONS
// ============================================================================

impl From<AccountRow> for Account {
    fn from(row: AccountRow) -> Self {
        Self {
            id: row.id,
            venue_id: row.venue_id,
            signing_address: row.signing_address,
            created_at: row.created_at,
            // Unknown labels fail closed: a draft account cannot trade.
            status: row.status.parse().unwrap_or(AccountStatus::Draft),
            party_id: row.party_id,
            investor_class: row.investor_class.and_then(|value| value.parse().ok()),
            close_only: row.close_only,
            kind: if row.kind.is_empty() {
                "customer".to_string()
            } else {
                row.kind
            },
        }
    }
}

impl From<TokenRow> for Token {
    fn from(row: TokenRow) -> Self {
        Self {
            ticker: row.ticker,
            decimals: row.decimals as u8,
            name: row.name,
        }
    }
}

impl From<MarketRow> for Market {
    fn from(row: MarketRow) -> Self {
        Self {
            id: row.id,
            base_ticker: row.base_ticker,
            quote_ticker: row.quote_ticker,
            tick_size: row.tick_size.to_u128(),
            lot_size: row.lot_size.to_u128(),
            min_size: row.min_size.to_u128(),
            maker_fee_bps: row.maker_fee_bps,
            taker_fee_bps: row.taker_fee_bps,
            max_slippage_bps: row.max_slippage_bps,
            venue_id: row.venue_id,
            investor_scope: row
                .investor_scope
                .parse()
                .unwrap_or(InvestorScope::ForeignOnly),
            status: row.status.parse().unwrap_or(MarketStatus::Halt),
            listing_notice_id: row.listing_notice_id,
        }
    }
}

impl From<OrderRow> for Order {
    fn from(row: OrderRow) -> Self {
        let price = row.price.to_u128();
        Self {
            id: row.id,
            account_id: row.account_id,
            command_id: row.command_id,
            market_id: row.market_id,
            price,
            size: row.size.to_u128(),
            side: row.side.parse().unwrap_or(crate::models::domain::Side::Buy),
            order_type: row
                .order_type
                .parse()
                .unwrap_or(crate::models::domain::OrderType::Limit),
            status: row
                .status
                .parse()
                .unwrap_or(crate::models::domain::OrderStatus::Pending),
            filled_size: row.filled_size.to_u128(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            quote_locked: 0,
            lock_price: price,
            match_keys: Vec::new(),
        }
    }
}

impl From<TradeRow> for Trade {
    fn from(row: TradeRow) -> Self {
        Self {
            id: row.id,
            market_id: row.market_id,
            buyer_account_id: row.buyer_account_id,
            seller_account_id: row.seller_account_id,
            buyer_order_id: row.buyer_order_id,
            seller_order_id: row.seller_order_id,
            price: row.price.to_u128(),
            size: row.size.to_u128(),
            quote_amount: row.quote_amount.to_u128(),
            buyer_fee: row.buyer_fee.to_u128(),
            seller_fee: row.seller_fee.to_u128(),
            maker_fee_bps_applied: row.maker_fee_bps_applied,
            taker_fee_bps_applied: row.taker_fee_bps_applied,
            side: if row.side == "buy" {
                Side::Buy
            } else {
                Side::Sell
            },
            timestamp: row.timestamp,
            fee_schedule_id: row.fee_schedule_id,
            buyer_vat: row.buyer_vat.to_u128(),
            seller_vat: row.seller_vat.to_u128(),
            tax_amount: row.tax_amount.to_u128(),
            tax_parameter_id: row.tax_parameter_id,
        }
    }
}

impl From<BalanceRow> for Balance {
    fn from(row: BalanceRow) -> Self {
        Self {
            account_id: row.account_id,
            token_ticker: row.token_ticker,
            available: row.available.to_u128(),
            locked: row.locked.to_u128(),
            withdrawing: row.withdrawing.to_u128(),
            updated_at: row.updated_at,
        }
    }
}
