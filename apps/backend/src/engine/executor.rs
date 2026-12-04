//! Trade execution now happens inside one ledger transaction in `command`.
//! This module remains so older import paths keep resolving during the move.

pub type AffectedBalances = std::collections::HashSet<(uuid::Uuid, String)>;
