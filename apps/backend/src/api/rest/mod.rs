use axum::{
    extract::DefaultBodyLimit,
    routing::{delete, get, post},
    Router,
};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::models::ApiResponse;

#[cfg(feature = "test-tools")]
pub mod admin;
pub mod apikeys;
pub mod bots;
pub mod candles;
pub mod desk;
pub mod devices;
#[cfg(feature = "test-tools")]
pub mod drip;
pub mod fees;
pub mod health;
pub mod info;
pub mod kyc;
pub mod ops;
pub mod ops_crud;
pub mod passkey;
pub use ops::OpsApiDoc;
pub mod preview;
pub mod public_d;
pub mod risk;
pub mod session;
pub mod stats;
pub mod trade;
pub mod transfers;
pub mod user;

#[cfg(not(feature = "test-tools"))]
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Exchange API",
        version = "0.1.0",
        description = "API for the Exchange"
    ),
    paths(
        health::health_check,
        info::info,
        user::user,
        trade::trade,
        candles::candles,
        apikeys::create_key,
        apikeys::list_keys,
        apikeys::revoke_key,
        risk::get_limits,
        risk::put_limits,
        stats::account_stats,
        devices::list_devices,
        bots::create_bot,
        bots::list_bots,
        bots::get_bot,
        bots::arm_bot,
        bots::pause_bot,
        bots::resume_bot,
        bots::stop_bot,
        bots::create_backtest,
        bots::get_backtest,
        session::open_session,
        session::close_session,
        passkey::register_options,
        passkey::register,
        passkey::login_options,
        passkey::login,
        kyc::upload_document,
        kyc::submit_application,
        kyc::get_application,
        kyc::reopen_application,
        kyc::cancel_reopen_application,
        kyc::export_destinations,
        kyc::export_consent,
        fees::fees,
        preview::preview,
        transfers::deposit_address,
        transfers::list_deposits,
        transfers::preview_withdrawal,
        transfers::create_withdrawal,
        transfers::cancel_withdrawal,
        transfers::list_withdrawals,
        transfers::fiat_reference,
        transfers::link_bank_account,
        transfers::list_bank_accounts,
        transfers::transfer_policy,
        public_d::venue,
        public_d::list_disclosures,
        public_d::get_disclosure,
        public_d::list_procedures,
        public_d::get_procedure,
        public_d::open_complaint,
        public_d::list_complaints,
        public_d::get_complaint,
    ),
    components(
        schemas(
            ApiResponse,
            // Unified error response
            crate::errors::ErrorResponse,
            apikeys::CreateApiKeyRequest,
            apikeys::ApiKeyCreated,
            apikeys::ApiKeyView,
            apikeys::ApiKeyList,
            apikeys::ApiKeyRevoked,
            risk::RiskLimitValues,
            risk::RiskLimitsResponse,
            stats::AccountStats,
            stats::MarketStat,
            devices::DeviceView,
            devices::DeviceList,
            kyc::ExportDestinations,
            bots::CreateBotRequest,
            bots::ArmBotRequest,
            bots::BotView,
            bots::BotEventView,
            bots::BotList,
            bots::BotDetail,
            bots::BacktestRequest,
            crate::strategy::backtest::BacktestWindow,
            crate::strategy::backtest::BacktestResult,
            crate::strategy::backtest::BacktestAccepted,
            crate::strategy::backtest::BacktestRecord,
            // Fee and preview types
            crate::models::api::ApiFeeSchedule,
            crate::models::api::FeesResponse,
            crate::models::api::PreviewRequest,
            crate::models::api::PreviewResponse,
            crate::models::api::ApiTaxTreatment,
            crate::models::api::PreviewBasis,
            // KYC types
            crate::models::api::KycDocumentUpload,
            crate::models::api::KycDocumentUploaded,
            crate::models::api::KycIdKind,
            crate::models::api::KycBeneficialOwner,
            crate::models::api::KycApplicationRequest,
            crate::models::api::KycApplicationSubmitted,
            crate::models::api::ApiKycDocument,
            crate::models::api::KycApplicationResponse,
            crate::models::domain::AccountStatus,
            crate::models::domain::PartyKind,
            // Info types
            crate::models::api::InfoRequest,
            crate::models::api::InfoResponse,
            // User types
            crate::models::api::UserRequest,
            crate::models::api::UserResponse,
            // Trade types
            crate::models::api::TradeRequest,
            crate::models::api::TradeResponse,
            crate::models::api::SessionRequest,
            crate::models::api::SessionResponse,
            crate::models::api::PasskeyRegisterOptions,
            crate::models::api::PasskeyRegisterRequest,
            crate::models::api::PasskeyLoginOptions,
            crate::models::api::PasskeyLoginRequest,
            crate::models::api::PasskeySessionResponse,
            // Candles types
            crate::models::api::CandlesRequest,
            crate::models::api::ApiCandle,
            crate::models::api::CandlesResponse,
            // API types (only expose API layer in OpenAPI, not domain)
            crate::models::domain::Token,
            crate::models::api::ApiMarket,
            crate::models::api::ApiOrder,
            crate::models::api::ApiTrade,
            crate::models::api::ApiBalance,
            // Transfer types
            crate::models::api::TransferEvent,
            crate::models::api::DepositAddressRequest,
            crate::models::api::DepositAddressResponse,
            crate::models::api::ApiDeposit,
            crate::models::api::DepositsResponse,
            crate::models::api::OwnerQuery,
            crate::models::api::ApiBeneficiary,
            crate::models::api::WithdrawalPreviewRequest,
            crate::models::api::WithdrawalPreviewResponse,
            crate::models::api::WithdrawalCreateRequest,
            crate::models::api::ApiWithdrawal,
            crate::models::api::WithdrawalsResponse,
            crate::models::api::FiatReferenceResponse,
            crate::models::api::BankAccountLinkRequest,
            crate::models::api::ApiBankAccount,
            crate::models::api::BankAccountsResponse,
            crate::models::api::TransferPolicyQuery,
            crate::models::api::TransferPolicyResponse,
            public_d::ComplaintRequest,
            // Enums are shared between API and domain
            crate::models::domain::Side,
            crate::models::domain::OrderType,
            crate::models::domain::OrderStatus,
        )
    ),
    tags(
        (name = "api", description = "General API endpoints"),
        (name = "info", description = "Information endpoints"),
        (name = "user", description = "User data endpoints"),
        (name = "trade", description = "Trading endpoints"),
        (name = "fees", description = "Published fee schedules"),
        (name = "kyc", description = "Identity records (venue vn only)"),
        (name = "transfers", description = "Deposits, withdrawals and VND bank links"),
        (name = "candles", description = "OHLCV candle data"),
        (name = "keys", description = "Customer API keys"),
        (name = "risk", description = "Customer order caps"),
        (name = "bots", description = "Customer grid and DCA bots")
    )
)]
pub struct ApiDoc;

#[cfg(feature = "test-tools")]
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Exchange API",
        version = "0.1.0",
        description = "API for the Exchange"
    ),
    paths(
        health::health_check,
        info::info,
        user::user,
        trade::trade,
        candles::candles,
        apikeys::create_key,
        apikeys::list_keys,
        apikeys::revoke_key,
        risk::get_limits,
        risk::put_limits,
        stats::account_stats,
        devices::list_devices,
        bots::create_bot,
        bots::list_bots,
        bots::get_bot,
        bots::arm_bot,
        bots::pause_bot,
        bots::resume_bot,
        bots::stop_bot,
        bots::create_backtest,
        bots::get_backtest,
        session::open_session,
        session::close_session,
        passkey::register_options,
        passkey::register,
        passkey::login_options,
        passkey::login,
        drip::drip,
        admin::admin_handler,
        kyc::upload_document,
        kyc::submit_application,
        kyc::get_application,
        kyc::reopen_application,
        kyc::cancel_reopen_application,
        kyc::export_destinations,
        kyc::export_consent,
        fees::fees,
        preview::preview,
        transfers::deposit_address,
        transfers::list_deposits,
        transfers::preview_withdrawal,
        transfers::create_withdrawal,
        transfers::cancel_withdrawal,
        transfers::list_withdrawals,
        transfers::fiat_reference,
        transfers::link_bank_account,
        transfers::list_bank_accounts,
        transfers::transfer_policy,
        public_d::venue,
        public_d::list_disclosures,
        public_d::get_disclosure,
        public_d::list_procedures,
        public_d::get_procedure,
        public_d::open_complaint,
        public_d::list_complaints,
        public_d::get_complaint,
    ),
    components(
        schemas(
            ApiResponse,
            crate::errors::ErrorResponse,
            apikeys::CreateApiKeyRequest,
            apikeys::ApiKeyCreated,
            apikeys::ApiKeyView,
            apikeys::ApiKeyList,
            apikeys::ApiKeyRevoked,
            risk::RiskLimitValues,
            risk::RiskLimitsResponse,
            stats::AccountStats,
            stats::MarketStat,
            devices::DeviceView,
            devices::DeviceList,
            kyc::ExportDestinations,
            bots::CreateBotRequest,
            bots::ArmBotRequest,
            bots::BotView,
            bots::BotEventView,
            bots::BotList,
            bots::BotDetail,
            bots::BacktestRequest,
            crate::strategy::backtest::BacktestWindow,
            crate::strategy::backtest::BacktestResult,
            crate::strategy::backtest::BacktestAccepted,
            crate::strategy::backtest::BacktestRecord,
            crate::models::api::ApiFeeSchedule,
            crate::models::api::FeesResponse,
            crate::models::api::PreviewRequest,
            crate::models::api::PreviewResponse,
            crate::models::api::ApiTaxTreatment,
            crate::models::api::PreviewBasis,
            crate::models::api::KycDocumentUpload,
            crate::models::api::KycDocumentUploaded,
            crate::models::api::KycIdKind,
            crate::models::api::KycBeneficialOwner,
            crate::models::api::KycApplicationRequest,
            crate::models::api::KycApplicationSubmitted,
            crate::models::api::ApiKycDocument,
            crate::models::api::KycApplicationResponse,
            crate::models::domain::AccountStatus,
            crate::models::domain::PartyKind,
            crate::models::api::InfoRequest,
            crate::models::api::InfoResponse,
            crate::models::api::UserRequest,
            crate::models::api::UserResponse,
            crate::models::api::TradeRequest,
            crate::models::api::TradeResponse,
            crate::models::api::SessionRequest,
            crate::models::api::SessionResponse,
            crate::models::api::PasskeyRegisterOptions,
            crate::models::api::PasskeyRegisterRequest,
            crate::models::api::PasskeyLoginOptions,
            crate::models::api::PasskeyLoginRequest,
            crate::models::api::PasskeySessionResponse,
            crate::models::api::DripRequest,
            crate::models::api::DripResponse,
            crate::models::api::AdminRequest,
            crate::models::api::AdminResponse,
            crate::models::api::CandlesRequest,
            crate::models::api::ApiCandle,
            crate::models::api::CandlesResponse,
            crate::models::domain::Token,
            crate::models::api::ApiMarket,
            crate::models::api::ApiOrder,
            crate::models::api::ApiTrade,
            crate::models::api::ApiBalance,
            // Transfer types
            crate::models::api::TransferEvent,
            crate::models::api::DepositAddressRequest,
            crate::models::api::DepositAddressResponse,
            crate::models::api::ApiDeposit,
            crate::models::api::DepositsResponse,
            crate::models::api::OwnerQuery,
            crate::models::api::ApiBeneficiary,
            crate::models::api::WithdrawalPreviewRequest,
            crate::models::api::WithdrawalPreviewResponse,
            crate::models::api::WithdrawalCreateRequest,
            crate::models::api::ApiWithdrawal,
            crate::models::api::WithdrawalsResponse,
            crate::models::api::FiatReferenceResponse,
            crate::models::api::BankAccountLinkRequest,
            crate::models::api::ApiBankAccount,
            crate::models::api::BankAccountsResponse,
            crate::models::api::TransferPolicyQuery,
            crate::models::api::TransferPolicyResponse,
            public_d::ComplaintRequest,
            crate::models::domain::Side,
            crate::models::domain::OrderType,
            crate::models::domain::OrderStatus,
        )
    ),
    tags(
        (name = "api", description = "General API endpoints"),
        (name = "info", description = "Information endpoints"),
        (name = "user", description = "User data endpoints"),
        (name = "trade", description = "Trading endpoints"),
        (name = "drip", description = "Test faucet"),
        (name = "admin", description = "Test administration"),
        (name = "fees", description = "Published fee schedules"),
        (name = "kyc", description = "Identity records (venue vn only)"),
        (name = "transfers", description = "Deposits, withdrawals and VND bank links"),
        (name = "candles", description = "OHLCV candle data"),
        (name = "keys", description = "Customer API keys"),
        (name = "risk", description = "Customer order caps"),
        (name = "bots", description = "Customer grid and DCA bots")
    )
)]
pub struct ApiDoc;

pub fn create_customer() -> Router<crate::AppState> {
    Router::new()
        .route("/api/health", get(health::health_check))
        .route("/api/info", post(info::info))
        .route("/api/user", post(user::user))
        .route("/api/trade", post(trade::trade))
        .route(
            "/api/keys",
            post(apikeys::create_key).get(apikeys::list_keys),
        )
        .route("/api/keys/{id}/revoke", post(apikeys::revoke_key))
        .route("/api/keys/{id}", delete(apikeys::revoke_key))
        .route("/api/keys/{id}/withdraw", post(apikeys::enable_withdraw))
        .route(
            "/api/risk-limits",
            get(risk::get_limits).put(risk::put_limits),
        )
        .route("/api/stats", get(stats::account_stats))
        .route("/api/devices", get(devices::list_devices))
        .route("/api/bots", post(bots::create_bot).get(bots::list_bots))
        .route("/api/bots/backtests", post(bots::create_backtest))
        .route("/api/bots/backtests/{id}", get(bots::get_backtest))
        .route("/api/bots/{id}", get(bots::get_bot))
        .route("/api/bots/{id}/arm", post(bots::arm_bot))
        .route("/api/bots/{id}/pause", post(bots::pause_bot))
        .route("/api/bots/{id}/resume", post(bots::resume_bot))
        .route("/api/bots/{id}/stop", post(bots::stop_bot))
        .route("/api/candles", post(candles::candles))
        .route("/api/fees", get(fees::fees))
        .route("/api/preview", post(preview::preview))
        .route(
            "/api/session",
            post(session::open_session).delete(session::close_session),
        )
        .route(
            "/api/passkey/register/options",
            post(passkey::register_options),
        )
        .route("/api/passkey/register", post(passkey::register))
        .route("/api/passkey/login/options", post(passkey::login_options))
        .route("/api/passkey/login", post(passkey::login))
        .route(
            "/api/kyc/documents",
            post(kyc::upload_document).layer(DefaultBodyLimit::max(kyc::UPLOAD_BODY_LIMIT)),
        )
        .route("/api/kyc/applications", post(kyc::submit_application))
        .route("/api/kyc/application", get(kyc::get_application))
        .route("/api/kyc/reopen", post(kyc::reopen_application))
        .route(
            "/api/kyc/reopen/cancel",
            post(kyc::cancel_reopen_application),
        )
        .route(
            "/api/kyc/export-destinations",
            get(kyc::export_destinations),
        )
        .route("/api/kyc/export-consent", post(kyc::export_consent))
        .route("/api/kyc/export", post(kyc::export_package))
        .route("/api/kyc/import", post(kyc::import_package))
        .route("/api/deposits/address", post(transfers::deposit_address))
        .route("/api/deposits", get(transfers::list_deposits))
        .route(
            "/api/withdrawals/preview",
            post(transfers::preview_withdrawal),
        )
        .route(
            "/api/withdrawals",
            post(transfers::create_withdrawal).get(transfers::list_withdrawals),
        )
        .route(
            "/api/withdrawals/{id}/cancel",
            post(transfers::cancel_withdrawal),
        )
        .route("/api/fiat/reference", get(transfers::fiat_reference))
        .route(
            "/api/fiat/bank-accounts",
            post(transfers::link_bank_account).get(transfers::list_bank_accounts),
        )
        .route("/api/transfers/policy", get(transfers::transfer_policy))
        .route("/api/venue", get(public_d::venue))
        .route("/api/disclosures", get(public_d::list_disclosures))
        .route("/api/disclosures/{id}", get(public_d::get_disclosure))
        .route("/api/procedures", get(public_d::list_procedures))
        .route("/api/procedures/{code}", get(public_d::get_procedure))
        .route(
            "/api/complaints",
            post(public_d::open_complaint).get(public_d::list_complaints),
        )
        .route("/api/complaints/{id}", get(public_d::get_complaint))
}

pub fn create_rest() -> Router<crate::AppState> {
    let router = create_customer()
        .merge(SwaggerUi::new("/api/docs").url("/api/openapi.json", ApiDoc::openapi()));
    #[cfg(feature = "test-tools")]
    let router = router
        .route("/api/drip", post(drip::drip))
        .route("/api/admin", post(admin::admin_handler));
    router
}

pub fn create_ops() -> Router<crate::AppState> {
    ops::router()
}
