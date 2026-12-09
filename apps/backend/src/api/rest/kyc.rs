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
    let root = kyc::store_root()?;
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
        documents::store_document(&state.db, &keys, &root, account.id, kind.trim(), &file).await?;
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
    get,
    path = "/api/kyc/application",
    responses(
        (status = 200, description = "The caller's own application, decrypted", body = KycApplicationResponse),
        (status = 401, description = "Unauthenticated", body = ErrorResponse),
        (status = 403, description = "Session belongs to another venue", body = ErrorResponse),
        (status = 503, description = "KYC disabled on this venue", body = ErrorResponse)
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
