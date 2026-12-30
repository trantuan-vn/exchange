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

    #[error("Venue mismatch")]
    VenueMismatch,

    #[error("Session version is not accepted on this book")]
    SessionVersion,

    #[error("Quote token is not the sealed profile")]
    QuoteNotProfile,

    #[error("This investor scope belongs to the Vietnam book")]
    ScopeVnOnly,

    #[error("Party kind is not accepted on this book")]
    RegimeParty,

    #[error("Product is out of scope")]
    ProductOutOfScope,

    #[error("Rail does not match the sealed quote")]
    RegimeRail,

    #[error("Gate belongs to another book")]
    RegimeGate,

    #[error("{message}")]
    ForeignBlocked { message: String },

    #[error("Report belongs to another book")]
    RegimeReport,

    #[error("API key has no permission")]
    KeyEmpty,

    #[error("Export consent is required")]
    ConsentRequired,

    #[error("Package identity does not match")]
    PackageIdentity,

    #[error("Mirror is forbidden on this book")]
    MirrorForbidden,

    #[error("Tax policy does not belong on this book")]
    TaxRegime,

    #[error("Venue database is not clean")]
    VenueDirty,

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

    #[error("Account queue is full")]
    AccountQueue,

    #[error("Market queue is full")]
    QueueFull,

    #[error("Market is shedding new orders")]
    Shed,

    #[error("Outcome is not yet known")]
    OutcomeUnknown,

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

    #[error("KYC record cannot be decrypted")]
    KycUnreadable,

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

    #[error("Custody is not open for this asset")]
    CustodyDisabled,

    #[error("Custody setup is incomplete for this asset")]
    CustodyIncomplete,

    #[error("Token is under custody; the faucet does not credit it")]
    CustodyAsset,

    #[error("The VND gateway is not open")]
    FiatDisabled,

    #[error("The VND gateway needs client, fee_tax and house bank accounts")]
    FiatIncomplete,

    #[error("Withdrawals and credits of this asset are halted by reconciliation")]
    ReconHalt,

    #[error("Beneficiary details are required")]
    BeneficiaryRequired,

    #[error("Destination is not valid for this asset")]
    AddressInvalid,

    #[error("Destination address is blocked")]
    AddressBlocked,

    #[error("Withdrawal limit exceeded")]
    LimitExceeded,

    #[error("Transfer purpose is required")]
    PurposeRequired,

    #[error("Account holder name does not match the approved record")]
    BankNameMismatch,

    #[error("Dedicated account is missing or invalid")]
    DedicatedAccountInvalid,

    #[error("Withdrawal is already signed")]
    WithdrawalSigned,

    #[error("A previous attempt is still on chain")]
    PreviousAttemptLive,

    #[error("Cold wallet signing is required")]
    ColdRequired,

    /// The onshore MPC cluster refused or could not reach threshold. The withdrawal stays put.
    #[error("MPC signing is not available")]
    MpcUnavailable,

    #[error("No VND price or exchange rate is in effect")]
    NoVndPrice,

    #[error("Approval needs a second person")]
    ApprovalNeedsSecond,

    #[error("Screening blocks approval")]
    ScreeningBlocked,

    #[error("Role does not allow this action")]
    RoleForbidden,

    #[error("KYC view is not allowed")]
    KycForbidden,

    #[error("Fee schedule is inside the 30 day window")]
    FeeWindow,

    #[error("Listing file is incomplete")]
    ListingIncomplete,

    #[error("Market is not halted")]
    MarketNotHalted,

    #[error("Disclosure is late")]
    DisclosureLate,

    #[error("Order does not close the position")]
    OrderNotClosing,

    #[error("Sweep amount exceeds the unswept balance")]
    SweepExceeds,

    #[error("Not found")]
    NotFound,

    #[error("Complaint not found")]
    ComplaintNotFound,

    #[error("Staff member is named in the complaint")]
    ComplaintConflict,

    #[error("Staff member is disabled")]
    StaffDisabled,

    #[error("Asset already exists")]
    AssetExists,

    #[error("Market already exists")]
    MarketExists,

    #[error("Asset is in use and can no longer be edited or removed")]
    AssetInUse,

    #[error("Market is in use and can no longer be edited or removed")]
    MarketInUse,

    #[error("Loosening a risk cap needs a second person")]
    RiskCapLoosen,

    #[error("effective_at cannot be in the past")]
    EffectiveInPast,

    #[error("Issuance is disabled")]
    IssuanceDisabled,

    #[error("House trading is disabled")]
    HouseDisabled,

    #[error("{message}")]
    PilotBlocked { message: String },

    #[error("Pilot is closed")]
    PilotClosed,

    #[error("House book is closed")]
    HouseClosed,

    #[error("House account already exists")]
    HouseExists,

    #[error("House book is busy")]
    HouseBusy,

    #[error("Asset is not ready")]
    AssetNotReady { message: String },

    #[error("Previous asset is still open")]
    PreviousAssetOpen,

    #[error("Simulated network is not allowed")]
    SimAsset,

    #[error("Network is unknown")]
    NetworkUnknown,

    #[error("Use asset go-live")]
    UseGoLive,

    #[error("Regulatory filing is overdue")]
    FilingOverdue,

    #[error("Filing is not the latest report")]
    FilingStale,

    #[error("Filing is incomplete")]
    FilingIncomplete,

    #[error("House order exceeds the house limit")]
    HouseLimit,

    #[error("House session does not match")]
    HouseSession,

    #[error("House trading is halted")]
    HouseHalted,

    #[error("House withdrawal cannot pay a client address")]
    HouseToClient,

    #[error("Client withdrawal cannot pay a house address")]
    ClientToHouse,

    #[error("Pool transfer exceeds the amount owed")]
    PoolExceeds,

    #[error("Ledger books do not match the trade")]
    PoolMismatch,

    #[error("Drill is unsafe while customer orders are open")]
    DrillUnsafe,

    #[error("Drill disclosure needs the drill label")]
    DrillLabel,

    #[error("Audit detail contains a personal number")]
    PiiInAudit,

    #[error("Staff are already bootstrapped")]
    StaffBootstrapped,

    #[error("API key is not allowed to call this route")]
    ApiKeyScope,

    #[error("API key is not allowed from this IP address")]
    ApiKeyIp,

    #[error("API key is not valid")]
    ApiKeyRevoked,

    #[error("Timestamp is outside the receive window")]
    Timestamp,

    #[error("Rate limit exceeded")]
    RateLimit { retry_after_secs: u64 },

    #[error("Risk caps are not configured")]
    RiskCapMissing,

    #[error("Order exceeds a risk limit")]
    RiskLimit,

    #[error("Limit price is outside the price band")]
    PriceBand,

    #[error("Daily loss limit reached")]
    DailyLoss,

    #[error("Risk acknowledgement does not match")]
    RiskAck,

    #[error("Bot is halted")]
    BotHalted,

    #[error("Bot not found")]
    BotNotFound,

    #[error("Candle history has a gap")]
    CandlesGap,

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
            "COMMAND_CONFLICT" => ExchangeError::CommandConflict,
            "KYC_INCOMPLETE" => ExchangeError::KycIncomplete,
            "SCREENING_REQUIRED" => ExchangeError::ScreeningRequired,
            "RELATED_PARTY" => ExchangeError::RelatedParty,
            "DUPLICATE_IDENTITY" => ExchangeError::DuplicateIdentity,
            "APPLICATION_PENDING" => ExchangeError::ApplicationPending,
            "OPEN_ORDERS" => ExchangeError::OpenOrders,
            "KYC_DISABLED" => ExchangeError::KycDisabled,
            "FORBIDDEN" => ExchangeError::Forbidden,
            "VENUE_MISMATCH" => ExchangeError::VenueMismatch,
            "SESSION_VERSION" => ExchangeError::SessionVersion,
            "QUOTE_NOT_PROFILE" => ExchangeError::QuoteNotProfile,
            "SCOPE_VN_ONLY" => ExchangeError::ScopeVnOnly,
            "REGIME_PARTY" => ExchangeError::RegimeParty,
            "PRODUCT_OUT_OF_SCOPE" => ExchangeError::ProductOutOfScope,
            "REGIME_RAIL" => ExchangeError::RegimeRail,
            "REGIME_GATE" => ExchangeError::RegimeGate,
            "FOREIGN_BLOCKED" => ExchangeError::ForeignBlocked {
                message: match &error {
                    sqlx::Error::Database(db) => db
                        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
                        .and_then(|pg| pg.detail())
                        .unwrap_or("license")
                        .to_string(),
                    _ => "license".into(),
                },
            },
            "REGIME_REPORT" => ExchangeError::RegimeReport,
            "KEY_EMPTY" => ExchangeError::KeyEmpty,
            "CONSENT_REQUIRED" => ExchangeError::ConsentRequired,
            "PACKAGE_IDENTITY" => ExchangeError::PackageIdentity,
            "MIRROR_FORBIDDEN" => ExchangeError::MirrorForbidden,
            "TAX_REGIME" => ExchangeError::TaxRegime,
            "VENUE_DIRTY" => ExchangeError::VenueDirty,
            "CUSTODY_DISABLED" => ExchangeError::CustodyDisabled,
            "CUSTODY_INCOMPLETE" => ExchangeError::CustodyIncomplete,
            "CUSTODY_ASSET" => ExchangeError::CustodyAsset,
            "FIAT_DISABLED" => ExchangeError::FiatDisabled,
            "FIAT_INCOMPLETE" => ExchangeError::FiatIncomplete,
            "RECON_HALT" => ExchangeError::ReconHalt,
            "BENEFICIARY_REQUIRED" => ExchangeError::BeneficiaryRequired,
            "ADDRESS_INVALID" => ExchangeError::AddressInvalid,
            "ADDRESS_BLOCKED" => ExchangeError::AddressBlocked,
            "LIMIT_EXCEEDED" => ExchangeError::LimitExceeded,
            "PURPOSE_REQUIRED" => ExchangeError::PurposeRequired,
            "BANK_NAME_MISMATCH" => ExchangeError::BankNameMismatch,
            "DEDICATED_ACCOUNT_INVALID" => ExchangeError::DedicatedAccountInvalid,
            "WITHDRAWAL_SIGNED" => ExchangeError::WithdrawalSigned,
            "PREVIOUS_ATTEMPT_LIVE" => ExchangeError::PreviousAttemptLive,
            "COLD_REQUIRED" => ExchangeError::ColdRequired,
            "NO_VND_PRICE" => ExchangeError::NoVndPrice,
            "APPROVAL_NEEDS_SECOND" => ExchangeError::ApprovalNeedsSecond,
            "SCREENING_BLOCKED" => ExchangeError::ScreeningBlocked,
            "ROLE_FORBIDDEN" => ExchangeError::RoleForbidden,
            "KYC_FORBIDDEN" => ExchangeError::KycForbidden,
            "FEE_WINDOW" => ExchangeError::FeeWindow,
            "LISTING_INCOMPLETE" => ExchangeError::ListingIncomplete,
            "MARKET_NOT_HALTED" => ExchangeError::MarketNotHalted,
            "DISCLOSURE_LATE" => ExchangeError::DisclosureLate,
            "ORDER_NOT_CLOSING" => ExchangeError::OrderNotClosing,
            "SWEEP_EXCEEDS" => ExchangeError::SweepExceeds,
            "COMPLAINT_NOT_FOUND" => ExchangeError::ComplaintNotFound,
            "COMPLAINT_CONFLICT" => ExchangeError::ComplaintConflict,
            "STAFF_DISABLED" => ExchangeError::StaffDisabled,
            "ASSET_EXISTS" => ExchangeError::AssetExists,
            "MARKET_EXISTS" => ExchangeError::MarketExists,
            "ASSET_IN_USE" => ExchangeError::AssetInUse,
            "MARKET_IN_USE" => ExchangeError::MarketInUse,
            "RISK_CAP_LOOSEN" => ExchangeError::RiskCapLoosen,
            "EFFECTIVE_IN_PAST" => ExchangeError::EffectiveInPast,
            "ISSUANCE_DISABLED" => ExchangeError::IssuanceDisabled,
            "HOUSE_DISABLED" => ExchangeError::HouseDisabled,
            "PILOT_BLOCKED" => ExchangeError::PilotBlocked {
                message: match &error {
                    sqlx::Error::Database(db) => db
                        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
                        .and_then(|pg| pg.detail())
                        .map(|detail| format!("PILOT_BLOCKED:{detail}"))
                        .unwrap_or_else(|| "PILOT_BLOCKED".into()),
                    _ => "PILOT_BLOCKED".into(),
                },
            },
            "PILOT_CLOSED" => ExchangeError::PilotClosed,
            "HOUSE_CLOSED" => ExchangeError::HouseClosed,
            "HOUSE_EXISTS" => ExchangeError::HouseExists,
            "HOUSE_BUSY" => ExchangeError::HouseBusy,
            "ASSET_NOT_READY" => ExchangeError::AssetNotReady {
                message: match &error {
                    sqlx::Error::Database(db) => db
                        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
                        .and_then(|pg| pg.detail())
                        .map(|detail| format!("ASSET_NOT_READY:{detail}"))
                        .unwrap_or_else(|| "ASSET_NOT_READY".into()),
                    _ => "ASSET_NOT_READY".into(),
                },
            },
            "PREVIOUS_ASSET_OPEN" => ExchangeError::PreviousAssetOpen,
            "SIM_ASSET" => ExchangeError::SimAsset,
            "NETWORK_UNKNOWN" => ExchangeError::NetworkUnknown,
            "USE_GO_LIVE" => ExchangeError::UseGoLive,
            "FILING_OVERDUE" => ExchangeError::FilingOverdue,
            "FILING_STALE" => ExchangeError::FilingStale,
            "FILING_INCOMPLETE" => ExchangeError::FilingIncomplete,
            "HOUSE_LIMIT" => ExchangeError::HouseLimit,
            "HOUSE_SESSION" => ExchangeError::HouseSession,
            "HOUSE_HALTED" => ExchangeError::HouseHalted,
            "HOUSE_TO_CLIENT" => ExchangeError::HouseToClient,
            "CLIENT_TO_HOUSE" => ExchangeError::ClientToHouse,
            "POOL_EXCEEDS" => ExchangeError::PoolExceeds,
            "POOL_MISMATCH" => ExchangeError::PoolMismatch,
            "DRILL_UNSAFE" => ExchangeError::DrillUnsafe,
            "DRILL_LABEL" => ExchangeError::DrillLabel,
            "PII_IN_AUDIT" => ExchangeError::PiiInAudit,
            "STAFF_BOOTSTRAPPED" => ExchangeError::StaffBootstrapped,
            "API_KEY_SCOPE" => ExchangeError::ApiKeyScope,
            "API_KEY_IP" => ExchangeError::ApiKeyIp,
            "API_KEY_REVOKED" => ExchangeError::ApiKeyRevoked,
            "TIMESTAMP" => ExchangeError::Timestamp,
            "RATE_LIMIT" => ExchangeError::RateLimit {
                retry_after_secs: 1,
            },
            "RISK_CAP_MISSING" => ExchangeError::RiskCapMissing,
            "RISK_LIMIT" => ExchangeError::RiskLimit,
            "PRICE_BAND" => ExchangeError::PriceBand,
            "DAILY_LOSS" => ExchangeError::DailyLoss,
            "RISK_ACK" => ExchangeError::RiskAck,
            "BOT_HALTED" => ExchangeError::BotHalted,
            "BOT_NOT_FOUND" => ExchangeError::BotNotFound,
            "CANDLES_GAP" => ExchangeError::CandlesGap,
            "ACCOUNT_QUEUE" => ExchangeError::AccountQueue,
            "QUEUE_FULL" => ExchangeError::QueueFull,
            "SHED" => ExchangeError::Shed,
            "OUTCOME_UNKNOWN" => ExchangeError::OutcomeUnknown,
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
            ExchangeError::VenueMismatch => "VENUE_MISMATCH".to_string(),
            ExchangeError::SessionVersion => "SESSION_VERSION".to_string(),
            ExchangeError::QuoteNotProfile => "QUOTE_NOT_PROFILE".to_string(),
            ExchangeError::ScopeVnOnly => "SCOPE_VN_ONLY".to_string(),
            ExchangeError::RegimeParty => "REGIME_PARTY".to_string(),
            ExchangeError::ProductOutOfScope => "PRODUCT_OUT_OF_SCOPE".to_string(),
            ExchangeError::RegimeRail => "REGIME_RAIL".to_string(),
            ExchangeError::RegimeGate => "REGIME_GATE".to_string(),
            ExchangeError::ForeignBlocked { .. } => "FOREIGN_BLOCKED".to_string(),
            ExchangeError::RegimeReport => "REGIME_REPORT".to_string(),
            ExchangeError::KeyEmpty => "KEY_EMPTY".to_string(),
            ExchangeError::ConsentRequired => "CONSENT_REQUIRED".to_string(),
            ExchangeError::PackageIdentity => "PACKAGE_IDENTITY".to_string(),
            ExchangeError::MirrorForbidden => "MIRROR_FORBIDDEN".to_string(),
            ExchangeError::TaxRegime => "TAX_REGIME".to_string(),
            ExchangeError::VenueDirty => "VENUE_DIRTY".to_string(),
            ExchangeError::CommandConflict => "COMMAND_CONFLICT".to_string(),
            ExchangeError::StoredFailure { code, .. } => code.clone(),
            ExchangeError::UserNotFound { .. } => "USER_NOT_FOUND".to_string(),
            ExchangeError::EngineSendFailed => "ENGINE_SEND_FAILED".to_string(),
            ExchangeError::EngineReceiveFailed => "ENGINE_RECEIVE_FAILED".to_string(),
            ExchangeError::AccountQueue => "ACCOUNT_QUEUE".to_string(),
            ExchangeError::QueueFull => "QUEUE_FULL".to_string(),
            ExchangeError::Shed => "SHED".to_string(),
            ExchangeError::OutcomeUnknown => "OUTCOME_UNKNOWN".to_string(),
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
            ExchangeError::KycUnreadable => "KYC_UNREADABLE".to_string(),
            ExchangeError::DocumentRejected => "DOCUMENT_REJECTED".to_string(),
            ExchangeError::DuplicateIdentity => "DUPLICATE_IDENTITY".to_string(),
            ExchangeError::ApplicationPending => "APPLICATION_PENDING".to_string(),
            ExchangeError::OpenOrders => "OPEN_ORDERS".to_string(),
            ExchangeError::ScreeningRequired => "SCREENING_REQUIRED".to_string(),
            ExchangeError::RelatedParty => "RELATED_PARTY".to_string(),
            ExchangeError::KycDisabled => "KYC_DISABLED".to_string(),
            ExchangeError::CustodyDisabled => "CUSTODY_DISABLED".to_string(),
            ExchangeError::CustodyIncomplete => "CUSTODY_INCOMPLETE".to_string(),
            ExchangeError::CustodyAsset => "CUSTODY_ASSET".to_string(),
            ExchangeError::FiatDisabled => "FIAT_DISABLED".to_string(),
            ExchangeError::FiatIncomplete => "FIAT_INCOMPLETE".to_string(),
            ExchangeError::ReconHalt => "RECON_HALT".to_string(),
            ExchangeError::BeneficiaryRequired => "BENEFICIARY_REQUIRED".to_string(),
            ExchangeError::AddressInvalid => "ADDRESS_INVALID".to_string(),
            ExchangeError::AddressBlocked => "ADDRESS_BLOCKED".to_string(),
            ExchangeError::LimitExceeded => "LIMIT_EXCEEDED".to_string(),
            ExchangeError::PurposeRequired => "PURPOSE_REQUIRED".to_string(),
            ExchangeError::BankNameMismatch => "BANK_NAME_MISMATCH".to_string(),
            ExchangeError::DedicatedAccountInvalid => "DEDICATED_ACCOUNT_INVALID".to_string(),
            ExchangeError::WithdrawalSigned => "WITHDRAWAL_SIGNED".to_string(),
            ExchangeError::PreviousAttemptLive => "PREVIOUS_ATTEMPT_LIVE".to_string(),
            ExchangeError::ColdRequired => "COLD_REQUIRED".to_string(),
            ExchangeError::MpcUnavailable => "MPC_UNAVAILABLE".to_string(),
            ExchangeError::NoVndPrice => "NO_VND_PRICE".to_string(),
            ExchangeError::ApprovalNeedsSecond => "APPROVAL_NEEDS_SECOND".to_string(),
            ExchangeError::ScreeningBlocked => "SCREENING_BLOCKED".to_string(),
            ExchangeError::RoleForbidden => "ROLE_FORBIDDEN".to_string(),
            ExchangeError::KycForbidden => "KYC_FORBIDDEN".to_string(),
            ExchangeError::FeeWindow => "FEE_WINDOW".to_string(),
            ExchangeError::ListingIncomplete => "LISTING_INCOMPLETE".to_string(),
            ExchangeError::MarketNotHalted => "MARKET_NOT_HALTED".to_string(),
            ExchangeError::DisclosureLate => "DISCLOSURE_LATE".to_string(),
            ExchangeError::OrderNotClosing => "ORDER_NOT_CLOSING".to_string(),
            ExchangeError::SweepExceeds => "SWEEP_EXCEEDS".to_string(),
            ExchangeError::NotFound => "NOT_FOUND".to_string(),
            ExchangeError::ComplaintNotFound => "COMPLAINT_NOT_FOUND".to_string(),
            ExchangeError::ComplaintConflict => "COMPLAINT_CONFLICT".to_string(),
            ExchangeError::StaffDisabled => "STAFF_DISABLED".to_string(),
            ExchangeError::AssetExists => "ASSET_EXISTS".to_string(),
            ExchangeError::MarketExists => "MARKET_EXISTS".to_string(),
            ExchangeError::AssetInUse => "ASSET_IN_USE".to_string(),
            ExchangeError::MarketInUse => "MARKET_IN_USE".to_string(),
            ExchangeError::RiskCapLoosen => "RISK_CAP_LOOSEN".to_string(),
            ExchangeError::EffectiveInPast => "EFFECTIVE_IN_PAST".to_string(),
            ExchangeError::IssuanceDisabled => "ISSUANCE_DISABLED".to_string(),
            ExchangeError::HouseDisabled => "HOUSE_DISABLED".to_string(),
            ExchangeError::PilotBlocked { .. } => "PILOT_BLOCKED".to_string(),
            ExchangeError::PilotClosed => "PILOT_CLOSED".to_string(),
            ExchangeError::HouseClosed => "HOUSE_CLOSED".to_string(),
            ExchangeError::HouseExists => "HOUSE_EXISTS".to_string(),
            ExchangeError::HouseBusy => "HOUSE_BUSY".to_string(),
            ExchangeError::AssetNotReady { .. } => "ASSET_NOT_READY".to_string(),
            ExchangeError::PreviousAssetOpen => "PREVIOUS_ASSET_OPEN".to_string(),
            ExchangeError::SimAsset => "SIM_ASSET".to_string(),
            ExchangeError::NetworkUnknown => "NETWORK_UNKNOWN".to_string(),
            ExchangeError::UseGoLive => "USE_GO_LIVE".to_string(),
            ExchangeError::FilingOverdue => "FILING_OVERDUE".to_string(),
            ExchangeError::FilingStale => "FILING_STALE".to_string(),
            ExchangeError::FilingIncomplete => "FILING_INCOMPLETE".to_string(),
            ExchangeError::HouseLimit => "HOUSE_LIMIT".to_string(),
            ExchangeError::HouseSession => "HOUSE_SESSION".to_string(),
            ExchangeError::HouseHalted => "HOUSE_HALTED".to_string(),
            ExchangeError::HouseToClient => "HOUSE_TO_CLIENT".to_string(),
            ExchangeError::ClientToHouse => "CLIENT_TO_HOUSE".to_string(),
            ExchangeError::PoolExceeds => "POOL_EXCEEDS".to_string(),
            ExchangeError::PoolMismatch => "POOL_MISMATCH".to_string(),
            ExchangeError::DrillUnsafe => "DRILL_UNSAFE".to_string(),
            ExchangeError::DrillLabel => "DRILL_LABEL".to_string(),
            ExchangeError::PiiInAudit => "PII_IN_AUDIT".to_string(),
            ExchangeError::StaffBootstrapped => "STAFF_BOOTSTRAPPED".to_string(),
            ExchangeError::ApiKeyScope => "API_KEY_SCOPE".to_string(),
            ExchangeError::ApiKeyIp => "API_KEY_IP".to_string(),
            ExchangeError::ApiKeyRevoked => "API_KEY_REVOKED".to_string(),
            ExchangeError::Timestamp => "TIMESTAMP".to_string(),
            ExchangeError::RateLimit { .. } => "RATE_LIMIT".to_string(),
            ExchangeError::RiskCapMissing => "RISK_CAP_MISSING".to_string(),
            ExchangeError::RiskLimit => "RISK_LIMIT".to_string(),
            ExchangeError::PriceBand => "PRICE_BAND".to_string(),
            ExchangeError::DailyLoss => "DAILY_LOSS".to_string(),
            ExchangeError::RiskAck => "RISK_ACK".to_string(),
            ExchangeError::BotHalted => "BOT_HALTED".to_string(),
            ExchangeError::BotNotFound => "BOT_NOT_FOUND".to_string(),
            ExchangeError::CandlesGap => "CANDLES_GAP".to_string(),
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
            ExchangeError::VenueMismatch => StatusCode::UNAUTHORIZED,
            ExchangeError::SessionVersion => StatusCode::UNAUTHORIZED,
            ExchangeError::QuoteNotProfile => StatusCode::BAD_REQUEST,
            ExchangeError::ScopeVnOnly => StatusCode::BAD_REQUEST,
            ExchangeError::RegimeParty => StatusCode::BAD_REQUEST,
            ExchangeError::ProductOutOfScope => StatusCode::BAD_REQUEST,
            ExchangeError::RegimeRail => StatusCode::BAD_REQUEST,
            ExchangeError::RegimeGate => StatusCode::CONFLICT,
            ExchangeError::ForeignBlocked { .. } => StatusCode::CONFLICT,
            ExchangeError::RegimeReport => StatusCode::CONFLICT,
            ExchangeError::KeyEmpty => StatusCode::BAD_REQUEST,
            ExchangeError::ConsentRequired => StatusCode::BAD_REQUEST,
            ExchangeError::PackageIdentity => StatusCode::BAD_REQUEST,
            ExchangeError::MirrorForbidden => StatusCode::CONFLICT,
            ExchangeError::TaxRegime => StatusCode::CONFLICT,
            ExchangeError::VenueDirty => StatusCode::CONFLICT,
            ExchangeError::CommandConflict => StatusCode::CONFLICT,
            ExchangeError::StoredFailure { code, .. } => match code.as_str() {
                "UNAUTHENTICATED" | "BAD_SIGNATURE" => StatusCode::UNAUTHORIZED,
                "FORBIDDEN" | "ACCOUNT_NOT_APPROVED" | "INVESTOR_SCOPE" | "SELF_APPROVAL" => {
                    StatusCode::FORBIDDEN
                }
                "COMMAND_CONFLICT"
                | "DUPLICATE_IDENTITY"
                | "APPLICATION_PENDING"
                | "OPEN_ORDERS"
                | "SCREENING_REQUIRED" => StatusCode::CONFLICT,
                "CUSTODY_INCOMPLETE"
                | "FIAT_INCOMPLETE"
                | "RECON_HALT"
                | "WITHDRAWAL_SIGNED"
                | "PREVIOUS_ATTEMPT_LIVE"
                | "COLD_REQUIRED" => StatusCode::CONFLICT,
                "ORDER_NOT_FOUND" | "TOKEN_NOT_FOUND" | "MARKET_NOT_FOUND" => StatusCode::NOT_FOUND,
                "ACCOUNT_QUEUE" => StatusCode::TOO_MANY_REQUESTS,
                "QUEUE_FULL" | "SHED" | "OUTCOME_UNKNOWN" => StatusCode::SERVICE_UNAVAILABLE,
                "KYC_DISABLED" | "CUSTODY_DISABLED" | "FIAT_DISABLED" => {
                    StatusCode::SERVICE_UNAVAILABLE
                }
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
            ExchangeError::KycUnreadable => StatusCode::SERVICE_UNAVAILABLE,
            ExchangeError::DocumentRejected => StatusCode::BAD_REQUEST,
            ExchangeError::DuplicateIdentity => StatusCode::CONFLICT,
            ExchangeError::ApplicationPending => StatusCode::CONFLICT,
            ExchangeError::OpenOrders => StatusCode::CONFLICT,
            ExchangeError::ScreeningRequired => StatusCode::CONFLICT,
            ExchangeError::RelatedParty => StatusCode::BAD_REQUEST,
            ExchangeError::KycDisabled => StatusCode::SERVICE_UNAVAILABLE,
            ExchangeError::CustodyDisabled => StatusCode::SERVICE_UNAVAILABLE,
            ExchangeError::CustodyIncomplete => StatusCode::CONFLICT,
            ExchangeError::CustodyAsset => StatusCode::BAD_REQUEST,
            ExchangeError::FiatDisabled => StatusCode::SERVICE_UNAVAILABLE,
            ExchangeError::FiatIncomplete => StatusCode::CONFLICT,
            ExchangeError::ReconHalt => StatusCode::CONFLICT,
            ExchangeError::BeneficiaryRequired => StatusCode::BAD_REQUEST,
            ExchangeError::AddressInvalid => StatusCode::BAD_REQUEST,
            ExchangeError::AddressBlocked => StatusCode::BAD_REQUEST,
            ExchangeError::LimitExceeded => StatusCode::BAD_REQUEST,
            ExchangeError::PurposeRequired => StatusCode::BAD_REQUEST,
            ExchangeError::BankNameMismatch => StatusCode::BAD_REQUEST,
            ExchangeError::DedicatedAccountInvalid => StatusCode::BAD_REQUEST,
            ExchangeError::WithdrawalSigned => StatusCode::CONFLICT,
            ExchangeError::PreviousAttemptLive => StatusCode::CONFLICT,
            ExchangeError::ColdRequired => StatusCode::CONFLICT,
            ExchangeError::MpcUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            ExchangeError::NoVndPrice => StatusCode::BAD_REQUEST,
            ExchangeError::ApprovalNeedsSecond => StatusCode::CONFLICT,
            ExchangeError::ScreeningBlocked => StatusCode::CONFLICT,
            ExchangeError::RoleForbidden => StatusCode::FORBIDDEN,
            ExchangeError::KycForbidden => StatusCode::FORBIDDEN,
            ExchangeError::FeeWindow => StatusCode::BAD_REQUEST,
            ExchangeError::ListingIncomplete => StatusCode::CONFLICT,
            ExchangeError::MarketNotHalted => StatusCode::CONFLICT,
            ExchangeError::DisclosureLate => StatusCode::CONFLICT,
            ExchangeError::OrderNotClosing => StatusCode::BAD_REQUEST,
            ExchangeError::SweepExceeds => StatusCode::BAD_REQUEST,
            ExchangeError::NotFound | ExchangeError::ComplaintNotFound => StatusCode::NOT_FOUND,
            ExchangeError::ComplaintConflict => StatusCode::CONFLICT,
            ExchangeError::StaffDisabled => StatusCode::FORBIDDEN,
            ExchangeError::AssetExists
            | ExchangeError::MarketExists
            | ExchangeError::AssetInUse
            | ExchangeError::MarketInUse
            | ExchangeError::RiskCapLoosen => StatusCode::CONFLICT,
            ExchangeError::EffectiveInPast => StatusCode::BAD_REQUEST,
            ExchangeError::IssuanceDisabled => StatusCode::CONFLICT,
            ExchangeError::HouseDisabled
            | ExchangeError::PilotBlocked { .. }
            | ExchangeError::PilotClosed
            | ExchangeError::HouseClosed
            | ExchangeError::HouseExists
            | ExchangeError::HouseBusy
            | ExchangeError::AssetNotReady { .. }
            | ExchangeError::PreviousAssetOpen
            | ExchangeError::SimAsset
            | ExchangeError::NetworkUnknown
            | ExchangeError::UseGoLive
            | ExchangeError::FilingOverdue
            | ExchangeError::FilingStale
            | ExchangeError::HouseHalted
            | ExchangeError::PoolExceeds
            | ExchangeError::PoolMismatch
            | ExchangeError::DrillUnsafe
            | ExchangeError::DrillLabel => StatusCode::CONFLICT,
            ExchangeError::FilingIncomplete
            | ExchangeError::HouseToClient
            | ExchangeError::ClientToHouse => StatusCode::BAD_REQUEST,
            ExchangeError::HouseLimit => StatusCode::TOO_MANY_REQUESTS,
            ExchangeError::HouseSession => StatusCode::FORBIDDEN,
            ExchangeError::PiiInAudit => StatusCode::BAD_REQUEST,
            ExchangeError::StaffBootstrapped => StatusCode::CONFLICT,
            ExchangeError::ApiKeyScope | ExchangeError::ApiKeyIp => StatusCode::FORBIDDEN,
            ExchangeError::ApiKeyRevoked => StatusCode::UNAUTHORIZED,
            ExchangeError::Timestamp
            | ExchangeError::RiskLimit
            | ExchangeError::PriceBand
            | ExchangeError::DailyLoss
            | ExchangeError::RiskAck
            | ExchangeError::CandlesGap => StatusCode::BAD_REQUEST,
            ExchangeError::RateLimit { .. } => StatusCode::TOO_MANY_REQUESTS,
            ExchangeError::RiskCapMissing => StatusCode::SERVICE_UNAVAILABLE,
            ExchangeError::BotHalted => StatusCode::CONFLICT,
            ExchangeError::BotNotFound => StatusCode::NOT_FOUND,
            ExchangeError::ParseError(_) => StatusCode::BAD_REQUEST,
            ExchangeError::UuidParseError(_) => StatusCode::BAD_REQUEST,
            // Server errors
            ExchangeError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::ClickHouse(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::EngineSendFailed => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::EngineReceiveFailed => StatusCode::INTERNAL_SERVER_ERROR,
            ExchangeError::AccountQueue => StatusCode::TOO_MANY_REQUESTS,
            ExchangeError::QueueFull | ExchangeError::Shed | ExchangeError::OutcomeUnknown => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            ExchangeError::UnlockFailed => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for ExchangeError {
    fn into_response(self) -> Response {
        let retry_after = match &self {
            ExchangeError::RateLimit { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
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

        let mut response = (status, body).into_response();
        if let Some(secs) = retry_after {
            let secs = secs.max(1);
            if let Ok(value) = axum::http::HeaderValue::from_str(&secs.to_string()) {
                response
                    .headers_mut()
                    .insert(axum::http::header::RETRY_AFTER, value);
            }
        }
        response
    }
}
