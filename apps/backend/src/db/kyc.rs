use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::models::db::{
    BeneficialOwnerRow, KycApplicationRow, KycDocumentRow, PartyAttributeRow, ScreeningResultRow,
};
use crate::models::domain::PartyKind;
use crate::venue;

const DOCUMENT_COLUMNS: &str =
    "id, account_id, application_id, kind, content_type, plaintext_sha256, \
     sealed_sha256, byte_length, created_at";

pub struct NewKycDocument<'a> {
    pub id: Uuid,
    pub account_id: Uuid,
    pub kind: &'a str,
    pub content_type: &'a str,
    pub plaintext_sha256: &'a [u8],
    pub sealed_sha256: &'a [u8],
    pub byte_length: i32,
}

/// Everything here is already sealed or hashed.
pub struct SealedApplication {
    pub account_id: Uuid,
    pub kind: PartyKind,
    pub id_hmac: Vec<u8>,
    pub fields: Vec<String>,
    pub ciphertexts: Vec<Vec<u8>>,
    pub document_ids: Vec<Uuid>,
    pub owner_hmacs: Vec<Vec<u8>>,
    pub owner_names: Vec<Vec<u8>>,
    pub owner_ids: Vec<Vec<u8>>,
}

pub struct NewScreeningResult<'a> {
    pub application_id: Uuid,
    pub list_name: &'a str,
    pub list_version: &'a str,
    pub outcome: &'a str,
    pub decided_by: Uuid,
    pub notes: Option<&'a str>,
}

impl Db {
    pub async fn insert_kyc_document(&self, document: &NewKycDocument<'_>) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO kyc_documents
                (id, account_id, kind, content_type, plaintext_sha256, sealed_sha256, byte_length)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(document.id)
        .bind(document.account_id)
        .bind(document.kind)
        .bind(document.content_type)
        .bind(document.plaintext_sha256)
        .bind(document.sealed_sha256)
        .bind(document.byte_length)
        .execute(&self.postgres)
        .await?;
        Ok(())
    }

    /// Approved profile returns to draft so the customer can submit a new application.
    pub async fn reopen_kyc_for_edit(&self, account_id: Uuid) -> Result<()> {
        sqlx::query("SELECT kyc_reopen_for_edit($1, $2)")
            .bind(venue::id())
            .bind(account_id)
            .execute(&self.postgres)
            .await
            .map_err(ExchangeError::from_raised)?;
        Ok(())
    }

    /// Restore approved after a customer edit that was not resubmitted.
    pub async fn cancel_kyc_customer_edit(&self, account_id: Uuid) -> Result<()> {
        sqlx::query("SELECT kyc_cancel_customer_edit($1, $2)")
            .bind(venue::id())
            .bind(account_id)
            .execute(&self.postgres)
            .await
            .map_err(ExchangeError::from_raised)?;
        Ok(())
    }

    /// Runs `submit_kyc_application`, which owns the `draft -> in_review` edge.
    pub async fn submit_kyc_application(
        &self,
        application: &SealedApplication,
        ip: Option<&str>,
    ) -> Result<Uuid> {
        let id: Uuid = sqlx::query_scalar(
            "SELECT submit_kyc_application($1, $2, $3::party_kind, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(venue::id())
        .bind(application.account_id)
        .bind(application.kind.as_str())
        .bind(&application.id_hmac)
        .bind(&application.fields)
        .bind(&application.ciphertexts)
        .bind(&application.document_ids)
        .bind(&application.owner_hmacs)
        .bind(&application.owner_names)
        .bind(&application.owner_ids)
        .bind(ip)
        .fetch_one(&self.postgres)
        .await
        .map_err(ExchangeError::from_raised)?;
        Ok(id)
    }

    pub async fn latest_kyc_application(
        &self,
        account_id: Uuid,
    ) -> Result<Option<KycApplicationRow>> {
        let row = sqlx::query_as::<_, KycApplicationRow>(
            r#"
            SELECT a.id, a.account_id, a.party_id, p.kind::TEXT AS party_kind,
                   a.submitted_at, a.decision, a.decision_reason
            FROM kyc_applications a
            JOIN parties p ON p.id = a.party_id
            JOIN accounts acc ON acc.id = a.account_id
            WHERE a.account_id = $1 AND acc.venue_id = $2
            ORDER BY a.submitted_at DESC, a.id DESC
            LIMIT 1
            "#,
        )
        .bind(account_id)
        .bind(venue::id())
        .fetch_optional(&self.postgres)
        .await?;
        Ok(row)
    }

    pub async fn kyc_application_account(&self, application_id: Uuid) -> Result<Option<Uuid>> {
        let account_id: Option<Uuid> = sqlx::query_scalar(
            r#"
            SELECT a.account_id
            FROM kyc_applications a
            JOIN accounts acc ON acc.id = a.account_id
            WHERE a.id = $1 AND acc.venue_id = $2
            "#,
        )
        .bind(application_id)
        .bind(venue::id())
        .fetch_optional(&self.postgres)
        .await?;
        Ok(account_id)
    }

    pub async fn party_attributes(&self, application_id: Uuid) -> Result<Vec<PartyAttributeRow>> {
        let rows = sqlx::query_as::<_, PartyAttributeRow>(
            "SELECT field, ciphertext FROM party_attributes WHERE application_id = $1 ORDER BY id",
        )
        .bind(application_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    pub async fn beneficial_owners(&self, application_id: Uuid) -> Result<Vec<BeneficialOwnerRow>> {
        let rows = sqlx::query_as::<_, BeneficialOwnerRow>(
            r#"
            SELECT name_ciphertext, id_ciphertext
            FROM beneficial_owners
            WHERE application_id = $1
            ORDER BY created_at, id
            "#,
        )
        .bind(application_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    pub async fn kyc_documents_for_application(
        &self,
        application_id: Uuid,
    ) -> Result<Vec<KycDocumentRow>> {
        let rows = sqlx::query_as::<_, KycDocumentRow>(&format!(
            "SELECT {DOCUMENT_COLUMNS} FROM kyc_documents WHERE application_id = $1 ORDER BY kind, id"
        ))
        .bind(application_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    pub async fn unattached_kyc_documents(&self, account_id: Uuid) -> Result<Vec<KycDocumentRow>> {
        let rows = sqlx::query_as::<_, KycDocumentRow>(&format!(
            "SELECT {DOCUMENT_COLUMNS} FROM kyc_documents \
             WHERE account_id = $1 AND application_id IS NULL ORDER BY created_at, id"
        ))
        .bind(account_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    pub async fn screening_results(&self, application_id: Uuid) -> Result<Vec<ScreeningResultRow>> {
        let rows = sqlx::query_as::<_, ScreeningResultRow>(
            r#"
            SELECT id, application_id, at, list_name, list_version, outcome::TEXT AS outcome,
                   decided_by, notes
            FROM screening_results
            WHERE application_id = $1
            ORDER BY at, id
            "#,
        )
        .bind(application_id)
        .fetch_all(&self.postgres)
        .await?;
        Ok(rows)
    }

    /// Insert only. Earlier rows are never changed; the latest row is the one approval reads.
    pub async fn insert_screening_result(&self, result: &NewScreeningResult<'_>) -> Result<Uuid> {
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO screening_results (application_id, list_name, list_version, outcome, decided_by, notes)
            VALUES ($1, $2, $3, $4::screening_outcome, $5, $6)
            RETURNING id
            "#,
        )
        .bind(result.application_id)
        .bind(result.list_name)
        .bind(result.list_version)
        .bind(result.outcome)
        .bind(result.decided_by)
        .bind(result.notes)
        .fetch_one(&self.postgres)
        .await?;
        Ok(id)
    }

    /// `subject_account_id` is the staff member's own customer account, if any. `apply_account_status`
    /// refuses to let them decide it.
    pub async fn insert_staff_member(
        &self,
        venue_id: &str,
        display_name: &str,
        subject_account_id: Option<Uuid>,
    ) -> Result<Uuid> {
        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO staff_members (venue_id, display_name, subject_account_id)
            VALUES ($1, $2, $3)
            RETURNING id
            "#,
        )
        .bind(venue_id)
        .bind(display_name)
        .bind(subject_account_id)
        .fetch_one(&self.postgres)
        .await?;
        Ok(id)
    }

    /// True when the staff member exists on the process venue.
    pub async fn staff_on_venue(&self, staff_id: Uuid) -> Result<bool> {
        let found: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM staff_members WHERE id = $1 AND venue_id = $2")
                .bind(staff_id)
                .bind(venue::id())
                .fetch_optional(&self.postgres)
                .await?;
        Ok(found.is_some())
    }
}
