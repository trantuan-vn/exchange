//! Integer money formulas shared by the matcher and `POST /api/preview`.
//! Posting to `ledger_entries` lives in `crate::db::ledger`.

pub mod money;

use crate::models::domain::PartyKind;

/// How a party's trades are taxed (spec B §10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxTreatment {
    /// Sales withhold tax per slice.
    Withholding,
    /// `vn_organization`: no withholding, buys open lots and sales dispose of them.
    CostBasis,
    /// No party, as on `internal`.
    None,
}

impl TaxTreatment {
    pub fn of(kind: Option<PartyKind>) -> Self {
        match kind {
            Some(
                PartyKind::VnIndividual
                | PartyKind::ForeignIndividual
                | PartyKind::ForeignOrganization,
            ) => TaxTreatment::Withholding,
            Some(PartyKind::VnOrganization) => TaxTreatment::CostBasis,
            None => TaxTreatment::None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TaxTreatment::Withholding => "withholding",
            TaxTreatment::CostBasis => "cost_basis",
            TaxTreatment::None => "none",
        }
    }
}

/// `ledger_entries.business_code` values carried per line on a trade slice.
pub mod codes {
    pub const TRADE_QUOTE: &str = "trade_quote";
    pub const TRADE_QUOTE_SURPLUS: &str = "trade_quote_surplus";
    pub const TRADE_QUOTE_FEE: &str = "trade_quote_fee";
    pub const FEE_VAT: &str = "fee_vat";
    pub const TAX_WITHHOLDING: &str = "tax_withholding";
}
