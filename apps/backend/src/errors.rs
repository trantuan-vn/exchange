use axum::{
    http::StatusCode,
    response::{IntoResponse, Json, Response},
};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

#[derive(Error, Debug)]
pub enum ExchangeError {
    // Business logic errors (4xx)
    #[error("Token '{ticker}' does not exist")]
    TokenNotFound { ticker: String },

    #[error("Market '{market_id}' does not exist")]
    MarketNotFound { market_id: String },

    #[error("Market '{market_id}' already exists")]
    MarketAlreadyExists { market_id: String },

    #[error("Invalid parameter: {message}")]
    InvalidParameter { message: String },

    #[error("Invalid price format")]
    InvalidPrice,

    #[error("Invalid size format")]
    InvalidSize,

    #[error("Invalid amount format")]
    InvalidAmount,

    #[error("Order value overflow or division error")]
    OrderValueOverflow,

    #[error("Price does not meet tick size requirement")]
    InvalidTickSize,

    #[error("Size does not meet lot size requirement")]
    InvalidLotSize,

    #[error("Size is below minimum required")]
    SizeBelowMinimum,

    #[error("Insufficient balance for token '{token_ticker}': required {required}")]
    InsufficientBalance {
        token_ticker: String,
        required: u128,
    },

    #[error("Order not found")]
    OrderNotFound,

    #[error("Market order is outside the price band")]
    MarketProtection,

    #[error("Authentication required")]
    Unauthenticated,

    #[error("Invalid signature")]
    BadSignature,

    #[error("Forbidden")]
    Forbidden,

    #[error("Command conflicts with a previous request")]
    CommandConflict,

    #[error("{message}")]
    StoredFailure { message: String, code: String },

    #[error("User '{address}' not found")]
    UserNotFound { address: String },

    #[error("Failed to send order to engine")]
    EngineSendFailed,

    #[error("Failed to receive response from engine")]
    EngineReceiveFailed,

    #[error("Failed to unlock balance")]
    UnlockFailed,

    #[error("Account is not approved")]
    AccountNotApproved,

    #[error("Account investor class is not allowed on this market")]
    InvestorScope,

    #[error("Staff member cannot decide their own account")]
    SelfApproval,

    #[error("Market is not trading")]
    MarketNotTrading,

    #[error("Quote token must be VND with 0 decimals")]
    QuoteNotVnd,

    #[error("No fee schedule is in effect")]
    FeeScheduleMissing,

    #[error("Tax exceeds sale proceeds")]
    TaxExceedsProceeds,

    #[error("Client IP address is required")]
    ClientIpRequired,

    #[error("KYC application is incomplete")]
    KycIncomplete,

    #[error("Document rejected")]
    DocumentRejected,

    #[error("Identity is already registered")]
    DuplicateIdentity,

    #[error("An application is already pending review")]
    ApplicationPending,

    #[error("Account has open orders")]
    OpenOrders,

    #[error("Screening is missing or not clear")]
    ScreeningRequired,

    #[error("Buyer and seller share a beneficial owner")]
    RelatedParty,

    #[error("KYC is disabled on this venue")]
    KycDisabled,

    // Infrastructure errors (5xx). The message is logged, never returned.
    #[error("Internal error: {0}")]
    Internal(String),

    // Infrastructure errors (5xx) - auto-converted
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("ClickHouse error: {0}")]
    ClickHouse(#[from] clickhouse::error::Error),

    #[error("Parse error: {0}")]
    ParseError(#[from] std::num::ParseIntError),

    #[error("UUID parse error: {0}")]
    UuidParseError(#[from] uuid::Error),
}

pub type Result<T> = std::result::Result<T, ExchangeError>;

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorResponse {
    pub error: String,
    pub code: String,
}

impl ExchangeError {
    /// Map a `RAISE EXCEPTION '<CODE>'` from a trigger or SQL function to its variant.
    /// Other errors pass through as `Database`.
    pub fn from_raised(error: sqlx::Error) -> Self {
        let code = match &error {
            sqlx::Error::Database(db_err) => db_err.message().trim().to_string(),
            _ => String::new(),
        };
        match code.as_str() {
            "QUOTE_NOT_VND" => ExchangeError::QuoteNotVnd,
            "INVALID_PARAMETER" => ExchangeError::InvalidParameter {
                message: "rejected by database rule".to_string(),
            },
            "SELF_APPROVAL" => ExchangeError::SelfApproval,
            "KYC_INCOMPLETE" => ExchangeError::KycIncomplete,
            "SCREENING_REQUIRED" => ExchangeError::ScreeningRequired,
            "RELATED_PARTY" => ExchangeError::RelatedParty,
            "DUPLICATE_IDENTITY" => ExchangeError::DuplicateIdentity,
            "APPLICATION_PENDING" => ExchangeError::ApplicationPending,
            "OPEN_ORDERS" => ExchangeError::OpenOrders,
            "KYC_DISABLED" => ExchangeError::KycDisabled,
            "FORBIDDEN" => ExchangeError::Forbidden,
            _ => ExchangeError::Database(error),
        }
    }

    /// Get the error code for this error
    pub fn error_code(&self) -> String {
        match self {
            ExchangeError::TokenNotFound { .. } => "TOKEN_NOT_FOUND".to_string(),
            ExchangeError::MarketNotFound { .. } => "MARKET_NOT_FOUND".to_string(),
            ExchangeError::MarketAlreadyExists { .. } => "MARKET_ALREADY_EXISTS".to_string(),
            ExchangeError::InvalidParameter { .. } => "INVALID_PARAMETER".to_string(),
            ExchangeError::InvalidPrice => "INVALID_PRICE".to_string(),
            ExchangeError::InvalidSize => "INVALID_SIZE".to_string(),
            ExchangeError::InvalidAmount => "INVALID_AMOUNT".to_string(),
            ExchangeError::OrderValueOverflow => "ORDER_VALUE_OVERFLOW".to_string(),
            ExchangeError::InvalidTickSize => "INVALID_TICK_SIZE".to_string(),
            ExchangeError::InvalidLotSize => "INVALID_LOT_SIZE".to_string(),
            ExchangeError::SizeBelowMinimum => "SIZE_BELOW_MINIMUM".to_string(),
            ExchangeError::InsufficientBalance { .. } => "INSUFFICIENT_BALANCE".to_string(),
            ExchangeError::OrderNotFound => "ORDER_NOT_FOUND".to_string(),
            ExchangeError::MarketProtection => "MARKET_PROTECTION".to_string(),
            ExchangeError::Unauthenticated => "UNAUTHENTICATED".to_string(),
            ExchangeError::BadSignature => "BAD_SIGNATURE".to_string(),
            ExchangeError::Forbidden => "FORBIDDEN".to_string(),
            ExchangeError::CommandConflict => "COMMAND_CONFLICT".to_string(),
            ExchangeError::StoredFailure { code, .. } => code.clone(),
            ExchangeError::UserNotFound { .. } => "USER_NOT_FOUND".to_string(),
            ExchangeError::EngineSendFailed => "ENGINE_SEND_FAILED".to_string(),
            ExchangeError::EngineReceiveFailed => "ENGINE_RECEIVE_FAILED".to_string(),
            ExchangeError::UnlockFailed => "UNLOCK_FAILED".to_string(),
            ExchangeError::AccountNotApproved => "ACCOUNT_NOT_APPROVED".to_string(),
            ExchangeError::InvestorScope => "INVESTOR_SCOPE".to_string(),
            ExchangeError::SelfApproval => "SELF_APPROVAL".to_string(),
            ExchangeError::MarketNotTrading => "MARKET_NOT_TRADING".to_string(),
            ExchangeError::QuoteNotVnd => "QUOTE_NOT_VND".to_string(),
            ExchangeError::FeeScheduleMissing => "FEE_SCHEDULE_MISSING".to_string(),
            ExchangeError::TaxExceedsProceeds => "TAX_EXCEEDS_PROCEEDS".to_string(),
            ExchangeError::ClientIpRequired => "CLIENT_IP_REQUIRED".to_string(),
            ExchangeError::KycIncomplete => "KYC_INCOMPLETE".to_string(),
            ExchangeError::DocumentRejected => "DOCUMENT_REJECTED".to_string(),
            ExchangeError::DuplicateIdentity => "DUPLICATE_IDENTITY".to_string(),
            ExchangeError::ApplicationPending => "APPLICATION_PENDING".to_string(),
            ExchangeError::OpenOrders => "OPEN_ORDERS".to_string(),
            ExchangeError::ScreeningRequired => "SCREENING_REQUIRED".to_string(),
            ExchangeError::RelatedParty => "RELATED_PARTY".to_string(),
            ExchangeError::KycDisabled => "KYC_DISABLED".to_string(),
            ExchangeError::Internal(_) => "INTERNAL_ERROR".to_string(),
            ExchangeError::Database(_) => "DATABASE_ERROR".to_string(),
            ExchangeError::ClickHouse(_) => "CLICKHOUSE_ERROR".to_string(),
            ExchangeError::ParseError(_) => "PARSE_ERROR".to_string(),
            ExchangeError::UuidParseError(_) => "UUID_PARSE_ERROR".to_string(),
        }
    }

    /// Get the HTTP status code for this error
    pub fn status_code(&self) -> StatusCode {
        match self {
            // Client errors
            ExchangeError::TokenNotFound { .. } => StatusCode::NOT_FOUND,
            ExchangeError::MarketNotFound { .. } => StatusCode::NOT_FOUND,
            ExchangeError::OrderNotFound => StatusCode::NOT_FOUND,
            ExchangeError::UserNotFound { .. } => StatusCode::NOT_FOUND,
            ExchangeError::MarketAlreadyExists { .. } => StatusCode::CONFLICT,
            ExchangeError::InvalidParameter { .. } => StatusCode::BAD_REQUEST,
            ExchangeError::InvalidPrice => StatusCode::BAD_REQUEST,
            ExchangeError::InvalidSize => StatusCode::BAD_REQUEST,
            ExchangeError::InvalidAmount => StatusCode::BAD_REQUEST,
            ExchangeError::OrderValueOverflow => StatusCode::BAD_REQUEST,
            ExchangeError::InvalidTickSize => StatusCode::BAD_REQUEST,
            ExchangeError::InvalidLotSize => StatusCode::BAD_REQUEST,
            ExchangeError::SizeBelowMinimum => StatusCode::BAD_REQUEST,
            ExchangeError::InsufficientBalance { .. } => StatusCode::BAD_REQUEST,
            ExchangeError::MarketProtection => StatusCode::BAD_REQUEST,
            ExchangeError::Unauthenticated => StatusCode::UNAUTHORIZED,
            ExchangeError::BadSignature => StatusCode::UNAUTHORIZED,
            ExchangeError::Forbidden => StatusCode::FORBIDDEN,
            ExchangeError::CommandConflict => StatusCode::CONFLICT,
            ExchangeError::StoredFailure { code, .. } => match code.as_str() {
                "UNAUTHENTICATED" | "BAD_SIGNATURE" => StatusCode::UNAUTHORIZED,
                "FORBIDDEN" | "ACCOUNT_NOT_APPROVED" | "INVESTOR_SCOPE" | "SELF_APPROVAL" => {
                    StatusCode::FORBIDDEN
                }
                "COMMAND_CONFLICT" | "DUPLICATE_IDENTITY" | "APPLICATION_PENDING" | "OPEN_ORDERS"
                | "SCREENING_REQUIRED" => StatusCode::CONFLICT,
                "ORDER_NOT_FOUND" | "TOKEN_NOT_FOUND" | "MARKET_NOT_FOUND" => StatusCode::NOT_FOUND,
                "KYC_DISABLED" => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::BAD_REQUEST,
            },
            ExchangeError::AccountNotApproved => StatusCode::FORBIDDEN,
            ExchangeError::InvestorScope => StatusCode::FORBIDDEN,
            ExchangeError::SelfApproval => StatusCode::FORBIDDEN,
            ExchangeError::MarketNotTrading => StatusCode::BAD_REQUEST,
            ExchangeError::QuoteNotVnd => StatusCode::BAD_REQUEST,
            ExchangeError::FeeScheduleMissing => StatusCode::BAD_REQUEST,
            ExchangeError::TaxExceedsProceeds => StatusCode::BAD_REQUEST,
            ExchangeError::ClientIpRequired => StatusCode::BAD_REQUEST,
            ExchangeError::KycIncomplete => StatusCode::BAD_REQUEST,
            ExchangeError::DocumentRejected => StatusCode::BAD_REQUEST,
            ExchangeError::DuplicateIdentity => StatusCode::CONFLICT,
            ExchangeError::ApplicationPending => StatusCode::CONFLICT,
            ExchangeError::OpenOrders => StatusCode::CONFLICT,
            ExchangeError::ScreeningRequired => StatusCode::CONFLICT,
            ExchangeError::RelatedParty => StatusCode::BAD_REQUEST,
            ExchangeError::KycDisabled => StatusCode::SERVICE_UNAVAILABLE,
            ExchangeError::ParseError(_) => StatusCode::BAD_REQUEST,
            ExchangeError::UuidParseError(_) => StatusCode::BAD_REQUEST,
            // Server errors
            ExchangeError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::ClickHouse(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::EngineSendFailed => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::EngineReceiveFailed => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::UnlockFailed => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for ExchangeError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let error_code = self.error_code();

        // For server errors, log the details but don't expose them
        let error_message = match &self {
            ExchangeError::Database(ref e) => {
                log::error!("Database error: {}", e);
                "Internal server error".to_string()
            }
            ExchangeError::ClickHouse(ref e) => {
                log::error!("ClickHouse error: {}", e);
                "Internal server error".to_string()
            }
            ExchangeError::Internal(ref message) => {
                log::error!("Internal error: {}", message);
                "Internal server error".to_string()
            }
            _ => self.to_string(),
        };

        let body = Json(ErrorResponse {
            error: error_message,
            code: error_code,
        });

        (status, body).into_response()
    }
}
