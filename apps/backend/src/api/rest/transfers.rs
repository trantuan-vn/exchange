//! Deposits, withdrawals and VND bank links (spec C 15). Owner only: an `account_id` naming
//! another account is refused with `FORBIDDEN`. Nothing here signs or reads a chain.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Uri};
use axum::Json;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::{self, ApiKeyRequest, ApiKeyUse, PeerIp};
use crate::custody::{addresses, deposits, policy, withdrawals};
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::fiat;
use crate::models::api::{
    ApiBankAccount, ApiWithdrawal, BankAccountLinkRequest, BankAccountsResponse,
    DepositAddressRequest, DepositAddressResponse, DepositsResponse, FiatReferenceResponse,
    OwnerQuery, TransferPolicyQuery, TransferPolicyResponse, WithdrawalCreateRequest,
    WithdrawalPreviewRequest, WithdrawalPreviewResponse, WithdrawalsResponse,
};
use crate::models::domain::{Account, InvestorClass};
use crate::venue;

const NETWORK_FEE: &str = "The network fee is paid by the venue and is not taken from the amount.";

fn parse<T: serde::de::DeserializeOwned>(body: &Value) -> Result<T> {
    serde_json::from_value(body.clone()).map_err(|error| ExchangeError::InvalidParameter {
        message: error.to_string(),
    })
}

async fn deny_api_key(
    state: &crate::AppState,
    headers: &HeaderMap,
    peer: Option<std::net::IpAddr>,
    method: &str,
    path_and_query: &str,
    body: &[u8],
) -> Result<()> {
    if !auth::api_key_attempt(headers) {
        return Ok(());
    }
    auth::authenticate_api_key(
        &state.db,
        &state.api_key_limits,
        ApiKeyRequest {
            headers,
            method,
            path_and_query,
            body,
            peer,
            use_kind: ApiKeyUse::Denied,
            claimed_account: None,
            command_id: None,
        },
    )
    .await?;
    Err(ExchangeError::ApiKeyScope)
}

async fn bearer_owner(
    state: &crate::AppState,
    headers: &HeaderMap,
    claimed: Option<Uuid>,
) -> Result<Account> {
    let account = auth::account_from_bearer(&state.db, headers).await?;
    if claimed.is_some_and(|claimed| claimed != account.id) {
        return Err(ExchangeError::Forbidden);
    }
    Ok(account)
}

fn api_withdrawal(withdrawal: withdrawals::Withdrawal) -> ApiWithdrawal {
    ApiWithdrawal {
        id: withdrawal.id,
        command_id: withdrawal.command_id,
        token_ticker: withdrawal.token_ticker,
        amount: withdrawal.amount.to_string(),
        destination: withdrawal.destination,
        status: withdrawal.status,
        tier: withdrawal.tier,
        tx_hash: withdrawal.tx_hash,
        created_at: withdrawal.created_at,
    }
}

fn api_bank_account(account: fiat::ClientBankAccount) -> ApiBankAccount {
    ApiBankAccount {
        id: account.id,
        kind: account.kind,
        bank_code: account.bank_code,
        last4: account.last4,
        created_at: account.created_at,
    }
}

#[utoipa::path(
    post,
    path = "/api/deposits/address",
    request_body = DepositAddressRequest,
    responses(
        (status = 200, description = "The owner's deposit address for the token", body = DepositAddressResponse),
        (status = 400, description = "Token without chain custody", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse),
        (status = 503, description = "No asset policy in force", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn deposit_address(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<DepositAddressResponse>> {
    let request: DepositAddressRequest = parse(&body)?;
    let account =
        auth::authenticate_command(&state.db, &headers, &body, request.account_id).await?;
    let token = request.token.trim();
    let address = addresses::deposit_address(&state.db, &account, token).await?;
    Ok(Json(DepositAddressResponse {
        token: token.to_string(),
        address: address.address,
        memo: address.memo,
    }))
}

#[utoipa::path(
    get,
    path = "/api/deposits",
    params(
        ("account_id" = Option<String>, Query, description = "Optional. Must be the session's own account")
    ),
    responses(
        (status = 200, description = "The owner's chain deposits, newest first", body = DepositsResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn list_deposits(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Query(query): Query<OwnerQuery>,
) -> Result<Json<DepositsResponse>> {
    let account = bearer_owner(&state, &headers, query.account_id).await?;
    Ok(Json(DepositsResponse {
        deposits: deposits::list(&state.db, account.id).await?,
    }))
}

#[utoipa::path(
    post,
    path = "/api/withdrawals/preview",
    request_body = WithdrawalPreviewRequest,
    responses(
        (status = 200, description = "Beneficiary requirement and tier; fees and tax stay on /api/preview", body = WithdrawalPreviewResponse),
        (status = 400, description = "Invalid amount", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse),
        (status = 503, description = "No asset policy in force", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn preview_withdrawal(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    auth::RawBody(raw): auth::RawBody,
) -> Result<Json<WithdrawalPreviewResponse>> {
    deny_api_key(
        &state,
        &headers,
        peer,
        "POST",
        auth::path_and_query(&uri),
        &raw,
    )
    .await?;
    let body: Value =
        serde_json::from_slice(&raw).map_err(|error| ExchangeError::InvalidParameter {
            message: error.to_string(),
        })?;
    let request: WithdrawalPreviewRequest = parse(&body)?;
    auth::authenticate_command(&state.db, &headers, &body, request.account_id).await?;
    Ok(Json(
        withdrawals::preview(&state.db, request.token.trim(), &request.amount).await?,
    ))
}

#[utoipa::path(
    post,
    path = "/api/withdrawals",
    request_body = WithdrawalCreateRequest,
    responses(
        (status = 200, description = "The request, after the balance is locked", body = ApiWithdrawal),
        (status = 400, description = "Gate refused before any lock", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse),
        (status = 409, description = "Command conflict or asset halted", body = ErrorResponse),
        (status = 503, description = "No asset policy in force", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn create_withdrawal(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    auth::RawBody(raw): auth::RawBody,
) -> Result<Json<ApiWithdrawal>> {
    deny_api_key(
        &state,
        &headers,
        peer,
        "POST",
        auth::path_and_query(&uri),
        &raw,
    )
    .await?;
    let body: Value =
        serde_json::from_slice(&raw).map_err(|error| ExchangeError::InvalidParameter {
            message: error.to_string(),
        })?;
    let request: WithdrawalCreateRequest = parse(&body)?;
    let account =
        auth::authenticate_command(&state.db, &headers, &body, request.account_id).await?;
    let client_ip = auth::resolve_client_ip(&headers, peer);
    let device_id = if venue::is_vn() {
        if client_ip.is_none() {
            return Err(ExchangeError::ClientIpRequired);
        }
        Some(
            state
                .db
                .upsert_device(account.id, auth::user_agent(&headers), client_ip.as_deref())
                .await?,
        )
    } else {
        None
    };
    let input = withdrawals::WithdrawalInput {
        command_id: request.command_id,
        token: request.token,
        amount: request.amount,
        destination: request.destination,
        purpose: request.purpose,
        beneficiary: request.beneficiary,
    };
    let origin = withdrawals::Origin {
        device_id,
        client_ip,
    };
    let withdrawal = withdrawals::request(&state.db, &account, &input, &origin).await?;
    Ok(Json(api_withdrawal(withdrawal)))
}

#[utoipa::path(
    post,
    path = "/api/withdrawals/{id}/cancel",
    params(("id" = Uuid, Path, description = "Withdrawal id")),
    responses(
        (status = 200, description = "Cancelled, or already cancelled", body = ApiWithdrawal),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse),
        (status = 409, description = "Already signed", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn cancel_withdrawal(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    Path(id): Path<Uuid>,
    auth::RawBody(raw): auth::RawBody,
) -> Result<Json<ApiWithdrawal>> {
    deny_api_key(
        &state,
        &headers,
        peer,
        "POST",
        auth::path_and_query(&uri),
        &raw,
    )
    .await?;
    let body = if raw.is_empty() {
        Value::Object(Default::default())
    } else {
        serde_json::from_slice(&raw).map_err(|error| ExchangeError::InvalidParameter {
            message: error.to_string(),
        })?
    };
    let claimed: OwnerQuery = parse(&body).unwrap_or_default();
    let account =
        auth::authenticate_command(&state.db, &headers, &body, claimed.account_id).await?;
    Ok(Json(api_withdrawal(
        withdrawals::cancel(&state.db, &account, id).await?,
    )))
}

#[utoipa::path(
    get,
    path = "/api/withdrawals",
    params(
        ("account_id" = Option<String>, Query, description = "Optional. Must be the session's own account")
    ),
    responses(
        (status = 200, description = "The owner's withdrawals, newest first", body = WithdrawalsResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn list_withdrawals(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    Query(query): Query<OwnerQuery>,
) -> Result<Json<WithdrawalsResponse>> {
    deny_api_key(
        &state,
        &headers,
        peer,
        "GET",
        auth::path_and_query(&uri),
        b"",
    )
    .await?;
    let account = bearer_owner(&state, &headers, query.account_id).await?;
    let withdrawals = withdrawals::list(&state.db, account.id).await?;
    Ok(Json(WithdrawalsResponse {
        withdrawals: withdrawals.into_iter().map(api_withdrawal).collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/api/fiat/reference",
    params(
        ("account_id" = Option<String>, Query, description = "Optional. Must be the session's own account")
    ),
    responses(
        (status = 200, description = "Code to put in the VND transfer narrative", body = FiatReferenceResponse),
        (status = 400, description = "Account not approved", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse),
        (status = 503, description = "No VND gateway on this venue", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn fiat_reference(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Query(query): Query<OwnerQuery>,
) -> Result<Json<FiatReferenceResponse>> {
    if !venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    let account = bearer_owner(&state, &headers, query.account_id).await?;
    if account.status != crate::models::domain::AccountStatus::Approved {
        return Err(ExchangeError::AccountNotApproved);
    }
    let keys = crate::kyc::keys()?;
    if account.investor_class == Some(InvestorClass::Foreign) {
        fiat::ensure_dedicated(&state.db, &keys, &account).await?;
    }
    Ok(Json(FiatReferenceResponse {
        code: fiat::payment_reference(&state.db, account.id).await?,
        account_number: fiat::venue_client_account_number(&state.db, &keys).await?,
    }))
}

#[utoipa::path(
    post,
    path = "/api/fiat/bank-accounts",
    request_body = BankAccountLinkRequest,
    responses(
        (status = 200, description = "Linked account, last four digits only", body = ApiBankAccount),
        (status = 400, description = "Name mismatch, foreign customer, or bad number", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse),
        (status = 503, description = "No VND gateway on this venue", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn link_bank_account(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<ApiBankAccount>> {
    if !venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    let request: BankAccountLinkRequest = parse(&body)?;
    let account =
        auth::authenticate_command(&state.db, &headers, &body, request.account_id).await?;
    let keys = crate::kyc::keys()?;
    let linked = fiat::link_bank_account(
        &state.db,
        &keys,
        &account,
        &request.account_number,
        &request.holder_name,
        &request.bank_code,
    )
    .await?;
    Ok(Json(api_bank_account(linked)))
}

#[utoipa::path(
    get,
    path = "/api/fiat/bank-accounts",
    params(
        ("account_id" = Option<String>, Query, description = "Optional. Must be the session's own account")
    ),
    responses(
        (status = 200, description = "Linked and dedicated accounts, last four digits only", body = BankAccountsResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Another account", body = ErrorResponse),
        (status = 503, description = "No VND gateway on this venue", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn list_bank_accounts(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Query(query): Query<OwnerQuery>,
) -> Result<Json<BankAccountsResponse>> {
    if !venue::is_vn() {
        return Err(ExchangeError::FiatDisabled);
    }
    let account = bearer_owner(&state, &headers, query.account_id).await?;
    let keys = crate::kyc::keys()?;
    let accounts = fiat::bank_accounts(&state.db, &keys, account.id).await?;
    Ok(Json(BankAccountsResponse {
        accounts: accounts.into_iter().map(api_bank_account).collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/api/transfers/policy",
    params(("token" = String, Query, description = "Token ticker")),
    responses(
        (status = 200, description = "What a sender needs: dust, minimum, confirmations", body = TransferPolicyResponse),
        (status = 503, description = "No asset policy in force", body = ErrorResponse)
    ),
    tag = "transfers"
)]
pub async fn transfer_policy(
    State(state): State<crate::AppState>,
    PeerIp(peer): PeerIp,
    headers: HeaderMap,
    uri: Uri,
    Query(query): Query<TransferPolicyQuery>,
) -> Result<Json<TransferPolicyResponse>> {
    deny_api_key(
        &state,
        &headers,
        peer,
        "GET",
        auth::path_and_query(&uri),
        b"",
    )
    .await?;
    let token = query.token.trim();
    let policy = policy::effective_policy(&state.db.postgres, venue::id(), token)
        .await?
        .ok_or(ExchangeError::CustodyDisabled)?;
    Ok(Json(TransferPolicyResponse {
        token: token.to_string(),
        dust_atoms: policy.dust_atoms.to_string(),
        min_withdrawal_atoms: policy.min_withdrawal_atoms.to_string(),
        confirmations_credit: policy.confirmations_credit,
        confirmations_final: policy.confirmations_final,
        network_fee: NETWORK_FEE.to_string(),
    }))
}
