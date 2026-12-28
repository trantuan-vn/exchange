//! Application validation (spec 6.1), sealing, and the owner's decrypted view.
//!
//! Validation runs before anything is sealed or written. Every format error is `KYC_INCOMPLETE`.

use std::collections::{BTreeMap, HashSet};

use chrono::{Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::kyc::SealedApplication;
use crate::db::Db;
use crate::errors::{ExchangeError, Result};
use crate::kyc::crypto::{normalize_national_id, normalize_passport, normalize_registration};
use crate::kyc::PiiKeys;
use crate::models::api::{
    ApiKycDocument, KycApplicationRequest, KycApplicationResponse, KycBeneficialOwner, KycIdKind,
};
use crate::models::db::KycDocumentRow;
use crate::models::domain::{Account, PartyKind};

const MAX_TEXT_CHARS: usize = 256;
const MAX_DEDICATED_ACCOUNT_REF_CHARS: usize = 64;
const MAX_REGISTRATION_CHARS: usize = 64;
const MAX_BENEFICIAL_OWNERS: usize = 64;
const MAX_DOCUMENTS: usize = 16;

/// Validated, normalized plaintext. Lives only in memory until sealed.
pub struct ValidatedApplication {
    pub kind: PartyKind,
    pub fields: Vec<(&'static str, String)>,
    pub id_hmac_input: IdentityKey,
    pub owners: Vec<ValidatedOwner>,
    pub document_ids: Vec<Uuid>,
}

pub enum IdentityKey {
    VnIndividual {
        national_id: String,
    },
    ForeignIndividual {
        nationality: String,
        passport: String,
    },
    Organization {
        registration_number: String,
    },
}

pub struct ValidatedOwner {
    pub full_name: String,
    pub id: SealedOwnerId,
}

/// Plaintext of `beneficial_owners.id_ciphertext`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SealedOwnerId {
    pub id_kind: KycIdKind,
    pub id_number: String,
    pub nationality: String,
}

impl IdentityKey {
    fn hmac(&self, keys: &PiiKeys) -> Vec<u8> {
        match self {
            IdentityKey::VnIndividual { national_id } => keys.hmac_vn_individual(national_id),
            IdentityKey::ForeignIndividual {
                nationality,
                passport,
            } => keys.hmac_foreign_individual(nationality, passport),
            IdentityKey::Organization {
                registration_number,
            } => keys.hmac_organization(registration_number),
        }
    }
}

impl SealedOwnerId {
    /// Beneficial owners use the individual rule for the document they declared.
    fn hmac(&self, keys: &PiiKeys) -> Vec<u8> {
        match self.id_kind {
            KycIdKind::NationalId => keys.hmac_vn_individual(&self.id_number),
            KycIdKind::Passport => keys.hmac_foreign_individual(&self.nationality, &self.id_number),
        }
    }
}

fn incomplete() -> ExchangeError {
    ExchangeError::KycIncomplete
}

fn text(value: &Option<String>) -> Result<String> {
    let value = value.as_deref().map(str::trim).unwrap_or_default();
    if value.is_empty()
        || value.chars().count() > MAX_TEXT_CHARS
        || value.chars().any(char::is_control)
    {
        return Err(incomplete());
    }
    Ok(value.to_string())
}

fn alpha2(value: &Option<String>) -> Result<String> {
    let value = value
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_ascii_uppercase();
    if value.len() != 2 || !value.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(incomplete());
    }
    Ok(value)
}

fn date_of_birth(value: &Option<String>, today: NaiveDate) -> Result<String> {
    let value = value.as_deref().map(str::trim).unwrap_or_default();
    if value.len() != 10 {
        return Err(incomplete());
    }
    let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| incomplete())?;
    if date.year() < 1900 || date > today {
        return Err(incomplete());
    }
    Ok(date.format("%Y-%m-%d").to_string())
}

fn national_id(value: &Option<String>) -> Result<String> {
    let value = normalize_national_id(value.as_deref().unwrap_or_default());
    if value.len() != 12 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(incomplete());
    }
    Ok(value)
}

fn passport(value: &Option<String>) -> Result<String> {
    let value = normalize_passport(value.as_deref().unwrap_or_default());
    if !(6..=12).contains(&value.len())
        || !value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(incomplete());
    }
    Ok(value)
}

fn phone(value: &Option<String>) -> Result<String> {
    let compact: String = value
        .as_deref()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let digits = compact.strip_prefix('+').unwrap_or(&compact);
    if !(8..=15).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(incomplete());
    }
    Ok(compact)
}

fn registration_number(value: &Option<String>) -> Result<String> {
    let value = normalize_registration(value.as_deref().unwrap_or_default());
    if value.is_empty()
        || value.chars().count() > MAX_REGISTRATION_CHARS
        || value.chars().any(char::is_control)
    {
        return Err(incomplete());
    }
    Ok(value)
}

fn dedicated_account_ref(value: &Option<String>) -> Result<String> {
    let value = value.as_deref().map(str::trim).unwrap_or_default();
    if value.is_empty()
        || value.chars().count() > MAX_DEDICATED_ACCOUNT_REF_CHARS
        || value.chars().any(char::is_control)
    {
        return Err(incomplete());
    }
    Ok(value.to_string())
}

fn owner(input: &KycBeneficialOwner) -> Result<ValidatedOwner> {
    let full_name = text(&Some(input.full_name.clone()))?;
    let id = match input.id_kind {
        KycIdKind::NationalId => {
            if let Some(nationality) = input.nationality.as_deref() {
                if !nationality.trim().eq_ignore_ascii_case("VN") {
                    return Err(incomplete());
                }
            }
            SealedOwnerId {
                id_kind: KycIdKind::NationalId,
                id_number: national_id(&Some(input.id_number.clone()))?,
                nationality: "VN".to_string(),
            }
        }
        KycIdKind::Passport => SealedOwnerId {
            id_kind: KycIdKind::Passport,
            id_number: passport(&Some(input.id_number.clone()))?,
            nationality: alpha2(&input.nationality)?,
        },
    };
    Ok(ValidatedOwner { full_name, id })
}

/// Spec 6.1. Only the fields of the declared kind are kept.
pub fn validate(request: &KycApplicationRequest, today: NaiveDate) -> Result<ValidatedApplication> {
    let kind = request.party_kind;
    let (fields, id_hmac_input): (Vec<(&'static str, String)>, IdentityKey) = match kind {
        PartyKind::VnIndividual => {
            let nationality = alpha2(&request.nationality)?;
            if nationality != "VN" {
                return Err(incomplete());
            }
            let national_id = national_id(&request.national_id)?;
            (
                vec![
                    ("full_name", text(&request.full_name)?),
                    (
                        "date_of_birth",
                        date_of_birth(&request.date_of_birth, today)?,
                    ),
                    ("nationality", nationality),
                    ("address", text(&request.address)?),
                    ("national_id", national_id.clone()),
                    ("phone", phone(&request.phone)?),
                ],
                IdentityKey::VnIndividual { national_id },
            )
        }
        PartyKind::ForeignIndividual => {
            let nationality = alpha2(&request.nationality)?;
            if nationality == "VN" {
                return Err(incomplete());
            }
            let passport = passport(&request.passport_number)?;
            (
                vec![
                    ("full_name", text(&request.full_name)?),
                    (
                        "date_of_birth",
                        date_of_birth(&request.date_of_birth, today)?,
                    ),
                    ("nationality", nationality.clone()),
                    ("address", text(&request.address)?),
                    ("passport_number", passport.clone()),
                    ("tax_residency", alpha2(&request.tax_residency)?),
                    (
                        "dedicated_account_ref",
                        dedicated_account_ref(&request.dedicated_account_ref)?,
                    ),
                ],
                IdentityKey::ForeignIndividual {
                    nationality,
                    passport,
                },
            )
        }
        PartyKind::VnOrganization => {
            let registration_number = registration_number(&request.registration_number)?;
            (
                vec![
                    ("legal_name", text(&request.legal_name)?),
                    ("registration_number", registration_number.clone()),
                    ("address", text(&request.address)?),
                    ("representative_name", text(&request.representative_name)?),
                    (
                        "representative_id",
                        national_id(&request.representative_id)?,
                    ),
                ],
                IdentityKey::Organization {
                    registration_number,
                },
            )
        }
        PartyKind::ForeignOrganization => {
            let registration_number = registration_number(&request.registration_number)?;
            (
                vec![
                    ("legal_name", text(&request.legal_name)?),
                    ("registration_number", registration_number.clone()),
                    ("address", text(&request.address)?),
                    ("tax_residency", alpha2(&request.tax_residency)?),
                    ("representative_name", text(&request.representative_name)?),
                    ("representative_id", passport(&request.representative_id)?),
                ],
                IdentityKey::Organization {
                    registration_number,
                },
            )
        }
    };

    let is_organization = matches!(
        kind,
        PartyKind::VnOrganization | PartyKind::ForeignOrganization
    );
    if is_organization {
        if request.beneficial_owners.is_empty()
            || request.beneficial_owners.len() > MAX_BENEFICIAL_OWNERS
        {
            return Err(incomplete());
        }
    } else if !request.beneficial_owners.is_empty() {
        return Err(incomplete());
    }
    let owners = request
        .beneficial_owners
        .iter()
        .map(owner)
        .collect::<Result<Vec<_>>>()?;

    if request.document_ids.is_empty() || request.document_ids.len() > MAX_DOCUMENTS {
        return Err(incomplete());
    }
    let unique: HashSet<Uuid> = request.document_ids.iter().copied().collect();
    if unique.len() != request.document_ids.len() {
        return Err(incomplete());
    }

    Ok(ValidatedApplication {
        kind,
        fields,
        id_hmac_input,
        owners,
        document_ids: request.document_ids.clone(),
    })
}

pub fn seal(
    keys: &PiiKeys,
    account_id: Uuid,
    application: &ValidatedApplication,
) -> Result<SealedApplication> {
    let mut fields = Vec::with_capacity(application.fields.len());
    let mut ciphertexts = Vec::with_capacity(application.fields.len());
    for (field, value) in &application.fields {
        fields.push((*field).to_string());
        ciphertexts.push(keys.seal(value.as_bytes())?);
    }
    let mut owner_hmacs = Vec::with_capacity(application.owners.len());
    let mut owner_names = Vec::with_capacity(application.owners.len());
    let mut owner_ids = Vec::with_capacity(application.owners.len());
    for owner in &application.owners {
        owner_hmacs.push(owner.id.hmac(keys));
        owner_names.push(keys.seal(owner.full_name.as_bytes())?);
        let id_json = serde_json::to_vec(&owner.id)
            .map_err(|error| ExchangeError::Internal(format!("encode owner id: {error}")))?;
        owner_ids.push(keys.seal(&id_json)?);
    }
    Ok(SealedApplication {
        account_id,
        kind: application.kind,
        id_hmac: application.id_hmac_input.hmac(keys),
        fields,
        ciphertexts,
        document_ids: application.document_ids.clone(),
        owner_hmacs,
        owner_names,
        owner_ids,
    })
}

/// Validate, seal and submit in one database transaction. Returns the new application id.
pub async fn submit(
    db: &Db,
    keys: &PiiKeys,
    account: &Account,
    request: &KycApplicationRequest,
    ip: Option<&str>,
) -> Result<Uuid> {
    super::ensure_own_venue(account)?;
    super::ensure_can_submit(account)?;
    let regime: String = sqlx::query_scalar("SELECT regime::text FROM venues WHERE id = $1")
        .bind(crate::venue::id())
        .fetch_one(&db.postgres)
        .await?;
    if regime == "licensed_foreign"
        && matches!(
            request.party_kind,
            PartyKind::VnIndividual | PartyKind::VnOrganization
        )
    {
        return Err(ExchangeError::RegimeParty);
    }
    let validated = validate(request, Utc::now().date_naive())?;
    let sealed = seal(keys, account.id, &validated)?;
    db.submit_kyc_application(&sealed, ip).await
}

fn api_document(row: KycDocumentRow) -> ApiKycDocument {
    ApiKycDocument {
        document_id: row.id,
        kind: row.kind,
        content_type: row.content_type,
        plaintext_sha256: hex::encode(row.plaintext_sha256),
        byte_length: row.byte_length,
        created_at: row.created_at,
    }
}

/// The account's latest application, decrypted. Never includes document bytes.
pub async fn load_view(
    db: &Db,
    keys: &PiiKeys,
    account: &Account,
) -> Result<KycApplicationResponse> {
    let uploaded_documents = db
        .unattached_kyc_documents(account.id)
        .await?
        .into_iter()
        .map(api_document)
        .collect();
    let mut view = KycApplicationResponse {
        status: account.status,
        party_kind: None,
        application_id: None,
        submitted_at: None,
        decision: None,
        decision_reason: None,
        fields: BTreeMap::new(),
        beneficial_owners: Vec::new(),
        documents: Vec::new(),
        uploaded_documents,
    };
    let Some(application) = db.latest_kyc_application(account.id).await? else {
        return Ok(view);
    };

    view.party_kind = application.party_kind.parse().ok();
    view.application_id = Some(application.id);
    view.submitted_at = Some(application.submitted_at);
    view.decision = application.decision;
    view.decision_reason = application.decision_reason;
    let attributes = db.party_attributes(application.id).await?;
    if attributes.is_empty() {
        log::error!("kyc fields missing for application {}", application.id);
        return Err(ExchangeError::KycUnreadable);
    }
    for attribute in attributes {
        match keys.open_string(&attribute.ciphertext) {
            Ok(value) => {
                view.fields.insert(attribute.field, value);
            }
            Err(error) => {
                log::error!("kyc field decrypt failed: {error}");
                return Err(ExchangeError::KycUnreadable);
            }
        }
    }
    for owner in db.beneficial_owners(application.id).await? {
        let opened = keys.open(&owner.id_ciphertext).and_then(|bytes| {
            serde_json::from_slice::<SealedOwnerId>(&bytes)
                .map_err(|error| ExchangeError::Internal(format!("decode owner id: {error}")))
        });
        match (opened, keys.open_string(&owner.name_ciphertext)) {
            (Ok(id), Ok(full_name)) => {
                view.beneficial_owners.push(KycBeneficialOwner {
                    full_name,
                    id_kind: id.id_kind,
                    id_number: id.id_number,
                    nationality: Some(id.nationality),
                });
            }
            (Err(error), _) | (_, Err(error)) => {
                log::error!("kyc owner decrypt failed: {error}");
                return Err(ExchangeError::KycUnreadable);
            }
        }
    }
    view.documents = db
        .kyc_documents_for_application(application.id)
        .await?
        .into_iter()
        .map(api_document)
        .collect();
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
    }

    fn vn_individual() -> KycApplicationRequest {
        KycApplicationRequest {
            party_kind: PartyKind::VnIndividual,
            full_name: Some("Nguyen Van A".to_string()),
            date_of_birth: Some("1990-01-31".to_string()),
            nationality: Some("vn".to_string()),
            address: Some("1 Le Loi, Ha Noi".to_string()),
            national_id: Some("0791 2345 6789".to_string()),
            phone: Some("+84 912 345 678".to_string()),
            passport_number: Some("IGNORED1".to_string()),
            tax_residency: None,
            dedicated_account_ref: None,
            legal_name: None,
            registration_number: None,
            representative_name: None,
            representative_id: None,
            document_ids: vec![Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)],
            beneficial_owners: Vec::new(),
        }
    }

    fn organization(kind: PartyKind) -> KycApplicationRequest {
        KycApplicationRequest {
            party_kind: kind,
            full_name: None,
            date_of_birth: None,
            nationality: None,
            address: Some("2 Nguyen Hue".to_string()),
            national_id: None,
            phone: None,
            passport_number: None,
            tax_residency: Some("SG".to_string()),
            dedicated_account_ref: None,
            legal_name: Some("Cong ty ABC".to_string()),
            registration_number: Some(" 0101 abc ".to_string()),
            representative_name: Some("Tran B".to_string()),
            representative_id: Some(if kind == PartyKind::VnOrganization {
                "001234567890".to_string()
            } else {
                "e1234567".to_string()
            }),
            document_ids: vec![Uuid::from_u128(1), Uuid::from_u128(2)],
            beneficial_owners: vec![KycBeneficialOwner {
                full_name: "Le C".to_string(),
                id_kind: KycIdKind::NationalId,
                id_number: "012345678901".to_string(),
                nationality: None,
            }],
        }
    }

    #[test]
    fn vn_individual_normalizes_and_drops_foreign_fields() {
        let validated = validate(&vn_individual(), today()).unwrap();
        let fields: BTreeMap<_, _> = validated.fields.iter().cloned().collect();
        assert_eq!(fields["national_id"], "079123456789");
        assert_eq!(fields["nationality"], "VN");
        assert_eq!(fields["phone"], "+84912345678");
        assert!(!fields.contains_key("passport_number"));
        assert!(matches!(
            validated.id_hmac_input,
            IdentityKey::VnIndividual { ref national_id } if national_id == "079123456789"
        ));
    }

    #[test]
    fn vn_individual_format_errors() {
        type Req = KycApplicationRequest;
        let cases: Vec<Box<dyn Fn(&mut Req)>> = vec![
            Box::new(|r: &mut Req| r.national_id = Some("12345678901".to_string())),
            Box::new(|r: &mut Req| r.national_id = Some("12345678901a".to_string())),
            Box::new(|r: &mut Req| r.nationality = Some("US".to_string())),
            Box::new(|r: &mut Req| r.date_of_birth = Some("1899-12-31".to_string())),
            Box::new(|r: &mut Req| r.date_of_birth = Some("2026-12-08".to_string())),
            Box::new(|r: &mut Req| r.date_of_birth = Some("1990-1-31".to_string())),
            Box::new(|r: &mut Req| r.phone = Some("1234567".to_string())),
            Box::new(|r: &mut Req| r.phone = Some("1234567890123456".to_string())),
            Box::new(|r: &mut Req| r.full_name = Some("   ".to_string())),
            Box::new(|r: &mut Req| r.address = None),
            Box::new(|r: &mut Req| r.document_ids.clear()),
            Box::new(|r: &mut Req| r.document_ids = vec![Uuid::from_u128(1), Uuid::from_u128(1)]),
            Box::new(|r: &mut Req| {
                r.beneficial_owners.push(KycBeneficialOwner {
                    full_name: "X".to_string(),
                    id_kind: KycIdKind::NationalId,
                    id_number: "012345678901".to_string(),
                    nationality: None,
                })
            }),
        ];
        for (index, mutate) in cases.iter().enumerate() {
            let mut request = vn_individual();
            mutate(&mut request);
            assert!(
                matches!(
                    validate(&request, today()),
                    Err(ExchangeError::KycIncomplete)
                ),
                "case {index} should be KYC_INCOMPLETE"
            );
        }
        let mut request = vn_individual();
        request.date_of_birth = Some("2026-12-07".to_string());
        assert!(validate(&request, today()).is_ok());
    }

    #[test]
    fn foreign_individual_rules() {
        let mut request = vn_individual();
        request.party_kind = PartyKind::ForeignIndividual;
        request.nationality = Some("us".to_string());
        request.passport_number = Some("x12 3456 7".to_string());
        request.tax_residency = Some("US".to_string());
        request.dedicated_account_ref = Some("VCB-0001".to_string());
        request.document_ids = vec![Uuid::from_u128(9)];
        let validated = validate(&request, today()).unwrap();
        assert!(matches!(
            validated.id_hmac_input,
            IdentityKey::ForeignIndividual { ref nationality, ref passport }
                if nationality == "US" && passport == "X1234567"
        ));
        let fields: BTreeMap<_, _> = validated.fields.iter().cloned().collect();
        assert!(!fields.contains_key("national_id"));
        assert!(!fields.contains_key("phone"));

        request.nationality = Some("VN".to_string());
        assert!(matches!(
            validate(&request, today()),
            Err(ExchangeError::KycIncomplete)
        ));
        request.nationality = Some("US".to_string());
        request.passport_number = Some("AB12".to_string());
        assert!(matches!(
            validate(&request, today()),
            Err(ExchangeError::KycIncomplete)
        ));
        request.passport_number = Some("X1234567".to_string());
        request.dedicated_account_ref = Some("x".repeat(65));
        assert!(matches!(
            validate(&request, today()),
            Err(ExchangeError::KycIncomplete)
        ));
    }

    #[test]
    fn organizations_need_owners_and_typed_representative() {
        for kind in [PartyKind::VnOrganization, PartyKind::ForeignOrganization] {
            let validated = validate(&organization(kind), today()).unwrap();
            assert!(matches!(
                validated.id_hmac_input,
                IdentityKey::Organization { ref registration_number } if registration_number == "0101ABC"
            ));
            assert_eq!(validated.owners.len(), 1);

            let mut request = organization(kind);
            request.beneficial_owners.clear();
            assert!(matches!(
                validate(&request, today()),
                Err(ExchangeError::KycIncomplete)
            ));

            let mut request = organization(kind);
            request.registration_number = Some("   ".to_string());
            assert!(matches!(
                validate(&request, today()),
                Err(ExchangeError::KycIncomplete)
            ));
        }
        let mut request = organization(PartyKind::VnOrganization);
        request.representative_id = Some("E1234567".to_string());
        assert!(matches!(
            validate(&request, today()),
            Err(ExchangeError::KycIncomplete)
        ));

        let mut request = organization(PartyKind::ForeignOrganization);
        request.tax_residency = None;
        assert!(matches!(
            validate(&request, today()),
            Err(ExchangeError::KycIncomplete)
        ));

        let mut request = organization(PartyKind::VnOrganization);
        request.beneficial_owners[0] = KycBeneficialOwner {
            full_name: "Smith".to_string(),
            id_kind: KycIdKind::Passport,
            id_number: "p 99887766".to_string(),
            nationality: None,
        };
        assert!(matches!(
            validate(&request, today()),
            Err(ExchangeError::KycIncomplete)
        ));
    }

    #[test]
    fn sealed_application_holds_no_plaintext_id() {
        let keys = PiiKeys::new([3u8; 32], [4u8; 32]).unwrap();
        let validated = validate(&vn_individual(), today()).unwrap();
        let sealed = seal(&keys, Uuid::nil(), &validated).unwrap();
        assert_eq!(sealed.id_hmac, keys.hmac("vn_individual:079123456789"));
        assert_eq!(sealed.fields.len(), sealed.ciphertexts.len());
        for ciphertext in &sealed.ciphertexts {
            assert!(!ciphertext.windows(12).any(|w| w == b"079123456789"));
        }
        let index = sealed
            .fields
            .iter()
            .position(|f| f == "national_id")
            .unwrap();
        assert_eq!(
            keys.open_string(&sealed.ciphertexts[index]).unwrap(),
            "079123456789"
        );
    }

    #[test]
    fn owner_keys_follow_individual_rules() {
        let keys = PiiKeys::new([3u8; 32], [4u8; 32]).unwrap();
        let validated = validate(&organization(PartyKind::VnOrganization), today()).unwrap();
        let sealed = seal(&keys, Uuid::nil(), &validated).unwrap();
        assert_eq!(
            sealed.owner_hmacs,
            vec![keys.hmac("vn_individual:012345678901")]
        );
        assert_eq!(sealed.id_hmac, keys.hmac("organization:0101ABC"));
    }
}
