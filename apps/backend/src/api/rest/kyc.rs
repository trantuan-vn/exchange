use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, State};
use axum::http::HeaderMap;
use axum::Json;
use serde_json::Value;

use crate::auth::{self, client_ip};
use crate::errors::{ErrorResponse, ExchangeError, Result};
use crate::kyc::{self, applications, documents};
use crate::models::api::{
    KycApplicationRequest, KycApplicationResponse, KycApplicationSubmitted, KycDocumentUpload,
    KycDocumentUploaded,
};
use crate::models::domain::AccountStatus;

/// Multipart framing on top of the 8 MiB file limit.
pub const UPLOAD_BODY_LIMIT: usize = documents::MAX_DOCUMENT_BYTES + 64 * 1024;

#[utoipa::path(
    post,
    path = "/api/kyc/documents",
    request_body(content = KycDocumentUpload, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "Document stored", body = KycDocumentUploaded),
        (status = 400, description = "Not JPEG, PNG or PDF, too large, or unknown kind", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 409, description = "Application pending", body = ErrorResponse),
        (status = 503, description = "KYC disabled on this venue", body = ErrorResponse)
    ),
    tag = "kyc"
)]
pub async fn upload_document(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    multipart: std::result::Result<Multipart, MultipartRejection>,
) -> Result<Json<KycDocumentUploaded>> {
    let keys = kyc::keys()?;
    let store = documents::DocumentStore::from_env()?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    kyc::ensure_can_submit(&account)?;

    let mut multipart = multipart.map_err(|_| ExchangeError::DocumentRejected)?;
    let mut kind: Option<String> = None;
    let mut file: Option<Vec<u8>> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ExchangeError::DocumentRejected)?
    {
        let name = field.name().map(str::to_string);
        match name.as_deref() {
            Some("kind") if kind.is_none() => {
                kind = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| ExchangeError::DocumentRejected)?,
                );
            }
            Some("file") if file.is_none() => {
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| ExchangeError::DocumentRejected)?;
                if bytes.len() > documents::MAX_DOCUMENT_BYTES {
                    return Err(ExchangeError::DocumentRejected);
                }
                file = Some(bytes.to_vec());
            }
            _ => return Err(ExchangeError::DocumentRejected),
        }
    }
    let (Some(kind), Some(file)) = (kind, file) else {
        return Err(ExchangeError::DocumentRejected);
    };

    let stored =
        documents::store_in(&state.db, &keys, &store, account.id, kind.trim(), &file).await?;
    Ok(Json(KycDocumentUploaded {
        document_id: stored.id,
        plaintext_sha256: hex::encode(stored.plaintext_sha256),
    }))
}

#[utoipa::path(
    post,
    path = "/api/kyc/applications",
    request_body = KycApplicationRequest,
    responses(
        (status = 200, description = "Application submitted; account is now in_review", body = KycApplicationSubmitted),
        (status = 400, description = "Missing or malformed field or document", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 409, description = "Application pending or identity already registered", body = ErrorResponse),
        (status = 503, description = "KYC disabled on this venue", body = ErrorResponse)
    ),
    tag = "kyc"
)]
pub async fn submit_application(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<KycApplicationSubmitted>> {
    let keys = kyc::keys()?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    // The serde error may quote field values, so it is dropped.
    let request: KycApplicationRequest =
        serde_json::from_value(body).map_err(|_| ExchangeError::KycIncomplete)?;
    let ip = client_ip(&headers);
    let user_agent = headers
        .get(axum::http::header::USER_AGENT)
        .map(|value| value.as_bytes())
        .unwrap_or_default();
    state
        .db
        .upsert_device(account.id, user_agent, ip.as_deref())
        .await?;
    let application_id =
        applications::submit(&state.db, &keys, &account, &request, ip.as_deref()).await?;
    Ok(Json(KycApplicationSubmitted {
        application_id,
        status: AccountStatus::InReview,
    }))
}

#[utoipa::path(
    post,
    path = "/api/kyc/reopen",
    responses(
        (status = 200, description = "Approved profile returned to draft for editing"),
        (status = 400, description = "Account is not approved", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 409, description = "Application is already in review", body = ErrorResponse)
    ),
    tag = "kyc"
)]
pub async fn reopen_application(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    state.db.reopen_kyc_for_edit(account.id).await?;
    Ok(Json(serde_json::json!({ "status": "draft" })))
}

#[utoipa::path(
    post,
    path = "/api/kyc/reopen/cancel",
    responses(
        (status = 200, description = "Customer edit cancelled; approved profile restored"),
        (status = 400, description = "Account is not in a cancellable edit", body = ErrorResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 409, description = "Application is already in review", body = ErrorResponse)
    ),
    tag = "kyc"
)]
pub async fn cancel_reopen_application(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    state.db.cancel_kyc_customer_edit(account.id).await?;
    Ok(Json(serde_json::json!({ "status": "approved" })))
}

#[utoipa::path(
    get,
    path = "/api/kyc/application",
    responses(
        (status = 200, description = "The caller's own application, decrypted", body = KycApplicationResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Session belongs to another venue", body = ErrorResponse),
        (status = 503, description = "KYC disabled on this venue, or stored fields cannot be decrypted", body = ErrorResponse)
    ),
    tag = "kyc"
)]
pub async fn get_application(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<KycApplicationResponse>> {
    let keys = kyc::keys()?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    Ok(Json(
        applications::load_view(&state.db, &keys, &account).await?,
    ))
}

#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct ExportConsentRequest {
    pub destination_venue: String,
    pub statement_sha256: String,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ExportDestinations {
    pub destinations: Vec<String>,
}

#[utoipa::path(
    get,
    path = "/api/kyc/export-destinations",
    responses(
        (status = 200, description = "Books that may receive an identity package", body = ExportDestinations),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 503, description = "KYC disabled on this venue", body = ErrorResponse)
    ),
    tag = "kyc"
)]
pub async fn export_destinations(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
) -> Result<Json<ExportDestinations>> {
    let _keys = kyc::keys()?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    Ok(Json(ExportDestinations {
        destinations: kyc::transfer::export_destinations(),
    }))
}

#[utoipa::path(post, path = "/api/kyc/export-consent", request_body = ExportConsentRequest, responses((status = 200, description = "Consent recorded")), tag = "kyc")]
pub async fn export_consent(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(request): Json<ExportConsentRequest>,
) -> Result<Json<Value>> {
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    let id = kyc::transfer::consent(
        &state.db,
        &account,
        &request.destination_venue,
        &request.statement_sha256,
    )
    .await?;
    Ok(Json(serde_json::json!({ "consent_id": id })))
}

#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct ExportPackageRequest {
    pub consent_id: uuid::Uuid,
    pub transit_key: String,
}

#[utoipa::path(post, path = "/api/kyc/export", request_body = ExportPackageRequest, responses((status = 200, description = "Sealed identity package")), tag = "kyc")]
pub async fn export_package(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(request): Json<ExportPackageRequest>,
) -> Result<Json<Value>> {
    let keys = kyc::keys()?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    Ok(Json(
        kyc::transfer::export_package(
            &state.db,
            &keys,
            &account,
            request.consent_id,
            &request.transit_key,
        )
        .await?,
    ))
}

#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct ImportPackageRequest {
    pub package: String,
    pub transit_key: String,
}

#[utoipa::path(post, path = "/api/kyc/import", request_body = ImportPackageRequest, responses((status = 200, description = "Identity imported as a draft")), tag = "kyc")]
pub async fn import_package(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(request): Json<ImportPackageRequest>,
) -> Result<Json<Value>> {
    let keys = kyc::keys()?;
    let account = auth::account_from_bearer(&state.db, &headers).await?;
    kyc::ensure_own_venue(&account)?;
    let id = kyc::transfer::import_package(
        &state.db,
        &keys,
        &account,
        &request.package,
        &request.transit_key,
    )
    .await?;
    Ok(Json(serde_json::json!({ "import_id": id })))
}
