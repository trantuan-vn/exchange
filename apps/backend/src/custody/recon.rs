//! Chain reconciliation (spec C 5.5). One row per run, clean or not. A dirty row closes
//! withdrawals and credits of the asset in the same transaction; nothing here reopens them.
//!
//! `chain_balance` is counted at a reference height `H = min tip - confirmations_final + 1` over
//! all sources, so sources at slightly different tips still agree. Deposits already posted to
//! `client_custody` but not yet at `H` are named in-flight lines and taken out of the ledger side;
//! without that, every fresh deposit would read as a gap and halt withdrawals.

use std::collections::{BTreeMap, HashMap, HashSet};

use sqlx::Row;
use uuid::Uuid;

use super::chain::{self, Agreement};
use super::policy::{self, AssetPolicy};
use crate::db::Db;
use crate::errors::Result;

#[derive(Debug, Clone)]
pub struct ChainRecon {
    pub token: String,
    /// `None` when the sources disagree.
    pub chain_balance: Option<i128>,
    pub custody_net: i128,
    pub in_flight: i128,
    pub chain_gap: i128,
    pub claim_gap: i128,
    pub shortfall: i128,
    pub clean: bool,
    pub reason: Option<String>,
}

pub async fn reconcile(db: &Db, policy: &AssetPolicy) -> Result<ChainRecon> {
    let venue_id = crate::venue::id();
    let token = policy.token_ticker.as_str();
    let custody: HashSet<String> =
        super::addresses::custody_addresses(&db.postgres, venue_id, token)
            .await?
            .into_iter()
            .filter(|(_, address)| address.book == "client")
            .map(|(address, _)| address)
            .collect();
    let sources = chain::source_tips(db, venue_id, token).await?;
    let observations = chain::observations(&db.postgres, venue_id, token).await?;
    let spends = chain::spends(&db.postgres, venue_id, token).await?;
    let min_tip = sources.iter().map(|(_, _, tip)| *tip).min().unwrap_or(0);
    let reference = min_tip - policy.confirmations_final + 1;

    let heights: HashMap<(Uuid, String), i64> = sqlx::query(
        r#"
        SELECT sp.source_id, sp.tx_hash, sp.block_height FROM chain_spends sp
        JOIN chain_sources s ON s.id = sp.source_id
        WHERE s.venue_id = $1 AND s.token_ticker = $2
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(&db.postgres)
    .await?
    .iter()
    .map(|row| -> Result<((Uuid, String), i64)> {
        Ok((
            (row.try_get("source_id")?, row.try_get("tx_hash")?),
            i64::from(row.try_get::<i32, _>("block_height")?),
        ))
    })
    .collect::<Result<_>>()?;

    let mut per_source: BTreeMap<Uuid, i128> = sources.iter().map(|(id, _, _)| (*id, 0)).collect();
    for observation in &observations {
        if observation.live
            && observation.block_height <= reference
            && custody.contains(&observation.address)
        {
            *per_source.entry(observation.source_id).or_default() += observation.amount as i128;
        }
    }
    for spend in &spends {
        let height = heights
            .get(&(spend.source_id, spend.tx_hash.clone()))
            .copied()
            .unwrap_or(i64::MAX);
        if spend.live && height <= reference && custody.contains(&spend.address) {
            *per_source.entry(spend.source_id).or_default() -= spend.amount as i128;
        }
    }
    let balances: HashSet<i128> = per_source.values().copied().collect();
    let mut disagree = balances.len() > 1 || sources.len() < policy.min_sources.max(1);
    let chain_balance = if disagree {
        None
    } else {
        balances.into_iter().next().or(Some(0))
    };

    let in_review: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM chain_transfers WHERE venue_id = $1 AND token_ticker = $2 AND status = 'review')",
    )
    .bind(venue_id)
    .bind(token)
    .fetch_one(&db.postgres)
    .await?;
    disagree |= in_review;

    let sums = sqlx::query(
        r#"
        SELECT
            COALESCE(SUM(debit - credit) FILTER (WHERE account = 'client_custody'), 0)::TEXT AS custody,
            (COALESCE(SUM(credit - debit) FILTER (WHERE account IN
                ('client_available', 'client_locked', 'withdrawal_broadcast')
                OR (account = 'suspense' AND COALESCE(business_code, '') NOT IN ('house_seen', 'house_credit'))), 0)
             + COALESCE((SELECT owed_to_house FROM pool_positions WHERE venue_id = $1 AND token_ticker = $2), 0))::TEXT AS claims,
            COALESCE(SUM(debit - credit) FILTER (WHERE account = 'shortfall'), 0)::TEXT AS shortfall
        FROM ledger_entries
        WHERE venue_id = $1 AND token_ticker = $2
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .fetch_one(&db.postgres)
    .await?;
    let custody_net = super::signed_atoms(&sums, "custody")?;
    let claims = super::signed_atoms(&sums, "claims")?;
    let shortfall = super::signed_atoms(&sums, "shortfall")?;

    let posted: Vec<(String, i32, i128)> = sqlx::query(
        r#"
        SELECT ct.tx_hash, ct.output_index, SUM(le.debit - le.credit)::TEXT AS net
        FROM ledger_entries le
        JOIN chain_transfers ct ON ct.id = le.chain_transfer_id
        WHERE le.venue_id = $1 AND le.token_ticker = $2 AND le.account = 'client_custody'
        GROUP BY ct.tx_hash, ct.output_index
        HAVING SUM(le.debit - le.credit) <> 0
        "#,
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(&db.postgres)
    .await?
    .iter()
    .map(|row| -> Result<(String, i32, i128)> {
        Ok((
            row.try_get("tx_hash")?,
            row.try_get("output_index")?,
            super::signed_atoms(row, "net")?,
        ))
    })
    .collect::<Result<_>>()?;
    let grouped = chain::by_output(&observations);
    let mut in_flight = 0i128;
    for (tx_hash, output_index, net) in posted {
        let reports = grouped
            .get(&(tx_hash, output_index))
            .cloned()
            .unwrap_or_default();
        let deep = match chain::agreement(&reports, policy.min_sources) {
            Agreement::Agreed { .. } => reports
                .iter()
                .filter(|report| report.live)
                .all(|report| report.block_height <= reference),
            _ => false,
        };
        if !deep {
            in_flight += net;
        }
    }

    let chain_gap = chain_balance
        .map(|balance| balance - (custody_net - in_flight))
        .unwrap_or(0);
    let claim_gap = claims - custody_net;
    let mut reasons = Vec::new();
    if disagree {
        reasons.push("sources_disagree");
    }
    if chain_gap.unsigned_abs() > policy.recon_tolerance_atoms {
        reasons.push("chain_gap");
    }
    if claim_gap > 0 {
        reasons.push("claim_gap");
    }
    if shortfall != 0 {
        reasons.push("shortfall");
    }
    let clean = reasons.is_empty();
    let reason = (!clean).then(|| reasons.join(","));

    let mut tx = db.begin_transaction().await?;
    sqlx::query(
        "INSERT INTO reconciliations (venue_id, token_ticker, chain_or_bank_balance, custody_or_bank_net, claim_gap, clean, reason)
         VALUES ($1, $2, $3::numeric, $4::numeric, $5::numeric, $6, $7)",
    )
    .bind(venue_id)
    .bind(token)
    .bind(chain_balance.unwrap_or(0).to_string())
    .bind((custody_net - in_flight).to_string())
    .bind(claim_gap.to_string())
    .bind(clean)
    .bind(&reason)
    .execute(&mut *tx)
    .await?;
    if let Some(reason) = &reason {
        policy::record_halt(&mut tx, token, true, reason).await?;
    }
    tx.commit().await?;

    crate::metrics::set_custody_gaps(token, chain_gap, claim_gap);
    for (_, name, tip) in &sources {
        crate::metrics::set_source_tip(token, name, *tip);
    }
    let counts = sqlx::query(
        "SELECT status::TEXT AS status, COUNT(*) AS n FROM withdrawal_requests
         WHERE venue_id = $1 AND token_ticker = $2 GROUP BY status",
    )
    .bind(venue_id)
    .bind(token)
    .fetch_all(&db.postgres)
    .await?;
    for row in counts {
        let status: String = row.try_get("status")?;
        crate::metrics::set_custody_withdrawals(token, &status, row.try_get("n")?);
    }

    Ok(ChainRecon {
        token: token.to_string(),
        chain_balance,
        custody_net,
        in_flight,
        chain_gap,
        claim_gap,
        shortfall,
        clean,
        reason,
    })
}
