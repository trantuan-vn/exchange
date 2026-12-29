//! Hot signing (feature `hot-signer`, spec C 8.3). Only the `signer` binary and the signing tests
//! compile this module. It writes attempts, signatures and request status; it never writes
//! `ledger_entries` and never touches `client_available`.
//!
//! The `signer` process asks the onshore MPC coordinator to sign. `SimSigner` remains the
//! in-process stand-in for the stage C policy tests. `KeyFileSigner` is not used by that process.

use std::path::{Path, PathBuf};

use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use super::addresses;
use super::chain;
use super::policy::{self, AssetPolicy};
use super::withdrawals::{self, Withdrawal};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignKind {
    Withdrawal,
    WalletTransfer,
}

/// What the coordinator checks before it asks participants to sign.
/// The bytes in `body` must be exactly the body rebuilt from these fields.
#[derive(Clone)]
pub struct SigningRequest {
    pub request_id: Uuid,
    pub subject_id: Uuid,
    pub attempt_id: Uuid,
    pub venue_id: String,
    pub token: String,
    pub tier: String,
    pub from: String,
    pub destination: String,
    pub amount: u128,
    pub gas: u128,
    pub nonce: i64,
    pub kind: SignKind,
    pub body: Vec<u8>,
}

#[allow(async_fn_in_trait)]
pub trait HotSigner {
    async fn sign(&self, request: &SigningRequest) -> Result<Vec<u8>>;

    /// Sign a real-chain body. Returns the body that was signed, which is an earlier one for the
    /// same payment when a previous answer was lost.
    async fn sign_chain(&self, request: &SigningRequest) -> Result<(Vec<u8>, Vec<u8>)> {
        Ok((request.body.clone(), self.sign(request).await?))
    }
}

/// Build, sign and store a real-chain transaction. Returns `(body, signature)`.
async fn sign_on_chain<S: HotSigner>(
    tx: &mut Transaction<'_, Postgres>,
    signer: &S,
    policy: &AssetPolicy,
    mut material: SigningRequest,
) -> Result<(Vec<u8>, Vec<u8>)> {
    use super::adapter::{envelope::Envelope, funding, keys, Declaration};
    let declaration = Declaration::of(policy)?;
    declaration.adapter()?;
    let internal = material.kind == SignKind::WalletTransfer;
    let wanted = funding::build(
        tx,
        policy,
        &declaration,
        &funding::Intent {
            id: material.attempt_id,
            subject_id: material.subject_id,
            from: &material.from,
            to: &material.destination,
            amount: material.amount,
            internal,
        },
    )
    .await?;
    material.from = wanted.from.clone();
    material.gas = wanted.fee;
    material.body = wanted.encode();
    let (body, signature) = signer.sign_chain(&material).await?;
    let refuse = || {
        log::warn!(
            "signature for {} does not fit its chain",
            material.subject_id
        );
        ExchangeError::MpcUnavailable
    };
    let signed = Envelope::decode(&body).ok_or_else(refuse)?;
    let same = Envelope {
        from: if internal {
            wanted.from.clone()
        } else {
            signed.from.clone()
        },
        from_path: if internal {
            wanted.from_path.clone()
        } else {
            signed.from_path.clone()
        },
        fee: signed.fee,
        funding: signed.funding.clone(),
        ..wanted
    };
    if same != signed {
        return Err(refuse());
    }
    let master = keys::load(&mut **tx)
        .await?
        .ok_or(ExchangeError::CustodyIncomplete)?;
    let jobs = signed
        .jobs(&master, &material.venue_id, &material.token)
        .ok_or_else(refuse)?;
    let (hash, raw) = signed.assemble(&jobs, &signature).ok_or_else(refuse)?;
    sqlx::query(
        "INSERT INTO chain_signed_txs (id, venue_id, token_ticker, kind, subject_id, tx_hash, body, raw)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(signed.id)
    .bind(&material.venue_id)
    .bind(&material.token)
    .bind(if internal { "wallet_transfer" } else { "withdrawal" })
    .bind(material.subject_id)
    .bind(hash)
    .bind(&body)
    .bind(raw)
    .execute(&mut **tx)
    .await?;
    Ok((body, signature))
}

/// Test signer: the signature is the SHA-256 of the `sim:` body. It holds no key share.
#[cfg(feature = "test-tools")]
pub struct SimSigner;

#[cfg(feature = "test-tools")]
impl HotSigner for SimSigner {
    async fn sign(&self, request: &SigningRequest) -> Result<Vec<u8>> {
        use sha2::Digest;
        Ok(Sha256::digest(&request.body).to_vec())
    }
}

/// Single-file HMAC key. The `signer` process does not load this. Kept so a path inside the
/// worktree is still rejected if a test points at one.
pub struct KeyFileSigner {
    key: Vec<u8>,
}

impl KeyFileSigner {
    pub fn load(path: &Path) -> Result<Self> {
        let path = path
            .canonicalize()
            .map_err(|error| ExchangeError::Internal(format!("hot key file: {error}")))?;
        if let Some(root) = git_worktree(&path) {
            return Err(ExchangeError::Internal(format!(
                "hot key file is inside the git worktree {}",
                root.display()
            )));
        }
        let key = std::fs::read(&path)
            .map_err(|error| ExchangeError::Internal(format!("hot key file: {error}")))?;
        if key.len() < 32 {
            return Err(ExchangeError::Internal(
                "hot key file holds fewer than 32 bytes".to_string(),
            ));
        }
        Ok(Self { key })
    }
}

impl HotSigner for KeyFileSigner {
    async fn sign(&self, request: &SigningRequest) -> Result<Vec<u8>> {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC accepts any key length");
        mac.update(&request.body);
        Ok(mac.finalize().into_bytes().to_vec())
    }
}

/// Same withdrawal and nonce always build the same attempt id, so a retry presents the same body
/// to the coordinator.
pub fn withdrawal_attempt_id(withdrawal_id: Uuid, nonce: i64) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("vn-withdrawal:{withdrawal_id}:{nonce}").as_bytes(),
    )
}

/// The nearest ancestor holding `.git`, if any.
pub fn git_worktree(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|dir| dir.join(".git").exists())
        .map(Path::to_path_buf)
}

#[derive(Debug, Clone)]
pub struct SignedAttempt {
    pub attempt_id: Uuid,
    pub withdrawal_id: Uuid,
    pub nonce: i64,
    pub tx_body: Vec<u8>,
    pub signature: Vec<u8>,
}

async fn existing_attempt(
    tx: &mut Transaction<'_, Postgres>,
    withdrawal_id: Uuid,
) -> Result<Option<SignedAttempt>> {
    let row = sqlx::query(
        r#"
        SELECT a.id, a.nonce, a.tx_body, s.signature FROM withdrawal_attempts a
        JOIN withdrawal_signatures s ON s.attempt_id = a.id
        WHERE a.withdrawal_id = $1 ORDER BY a.nonce DESC LIMIT 1
        "#,
    )
    .bind(withdrawal_id)
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|row| {
        Ok(SignedAttempt {
            attempt_id: row.try_get("id")?,
            withdrawal_id,
            nonce: row.try_get("nonce")?,
            tx_body: row
                .try_get::<Option<Vec<u8>>, _>("tx_body")?
                .unwrap_or_default(),
            signature: row.try_get("signature")?,
        })
    })
    .transpose()
}

/// Latest reconciliation of the token is clean, newer than `since`, and within `recon_max_age`.
async fn recon_fresh(
    tx: &mut Transaction<'_, Postgres>,
    policy: &AssetPolicy,
    since: chrono::DateTime<chrono::Utc>,
) -> Result<bool> {
    let open = policy::controls(&mut **tx, crate::venue::id(), &policy.token_ticker)
        .await?
        .is_some_and(|controls| controls.withdrawals_enabled);
    if !open {
        return Ok(false);
    }
    Ok(sqlx::query_scalar(
        r#"
        SELECT COALESCE((
            SELECT clean AND at > $3 AND at >= CURRENT_TIMESTAMP - make_interval(secs => $4::double precision)
            FROM reconciliations
            WHERE venue_id = $1 AND token_ticker = $2
            ORDER BY id DESC LIMIT 1
        ), FALSE)
        "#,
    )
    .bind(crate::venue::id())
    .bind(&policy.token_ticker)
    .bind(since)
    .bind(policy.recon_max_age_seconds as f64)
    .fetch_one(&mut **tx)
    .await?)
}

/// Amount signed today (UTC) for requests of `tier`, one count per signature, so a rebroadcast
/// counts again on its own day and a request that later went `dead` still counts.
async fn signed_today(tx: &mut Transaction<'_, Postgres>, token: &str, tier: &str) -> Result<u128> {
    let total: String = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(w.amount), 0)::TEXT
        FROM withdrawal_signatures s
        JOIN withdrawal_attempts a ON a.id = s.attempt_id
        JOIN withdrawal_requests w ON w.id = a.withdrawal_id
        WHERE w.venue_id = $1 AND w.token_ticker = $2 AND w.tier = $3::wallet_tier
          AND s.signed_at >= date_trunc('day', CURRENT_TIMESTAMP AT TIME ZONE 'UTC') AT TIME ZONE 'UTC'
        "#,
    )
    .bind(crate::venue::id())
    .bind(token)
    .bind(tier)
    .fetch_one(&mut **tx)
    .await?;
    total
        .parse()
        .map_err(|_| ExchangeError::Internal(format!("signed total {total} is not an integer")))
}

async fn lock(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Option<(Withdrawal, Option<Uuid>, Option<Uuid>)>> {
    let row = sqlx::query(
        r#"
        SELECT id, command_id, account_id, token_ticker, amount::TEXT AS amount, destination,
               status::TEXT AS status, tier::TEXT AS tier, created_at, approver_a, approver_b
        FROM withdrawal_requests WHERE id = $1 AND venue_id = $2 FOR UPDATE
        "#,
    )
    .bind(id)
    .bind(crate::venue::id())
    .fetch_optional(&mut **tx)
    .await?;
    row.map(|row| {
        Ok((
            Withdrawal {
                id: row.try_get("id")?,
                command_id: row.try_get("command_id")?,
                account_id: row.try_get("account_id")?,
                token_ticker: row.try_get("token_ticker")?,
                amount: super::atoms(&row, "amount")?,
                destination: row.try_get("destination")?,
                status: row.try_get("status")?,
                tier: row.try_get("tier")?,
                tx_hash: None,
                created_at: row.try_get("created_at")?,
            },
            row.try_get("approver_a")?,
            row.try_get("approver_b")?,
        ))
    })
    .transpose()
}

/// Sign one withdrawal. `Ok(None)` means the request is not signable now (not `approved`, a warm
/// request missing an approver, or moved back to `awaiting_approval` by the hot daily cap).
/// A request that already has a signature returns that signature; no second body is signed.
pub async fn sign_withdrawal<S: HotSigner>(
    db: &Db,
    signer: &S,
    id: Uuid,
) -> Result<Option<SignedAttempt>> {
    let mut tx = db.begin_transaction().await?;
    let Some((mut request, approver_a, approver_b)) = lock(&mut tx, id).await? else {
        return Err(ExchangeError::InvalidParameter {
            message: format!("unknown withdrawal {id}"),
        });
    };
    match request.status.as_str() {
        "signed" | "broadcast" | "final" | "dead" => return existing_attempt(&mut tx, id).await,
        "needs_cold" => return Err(ExchangeError::ColdRequired),
        "approved" => {}
        _ => return Ok(None),
    }
    if crate::assurance::signing_blocked() {
        return Err(ExchangeError::MpcUnavailable);
    }
    let tier = request.tier.clone().unwrap_or_default();
    match tier.as_str() {
        "cold" => return Err(ExchangeError::ColdRequired),
        "warm" => {
            if approver_a.is_none() || approver_b.is_none() || approver_a == approver_b {
                return Ok(None);
            }
        }
        "hot" => {}
        _ => return Ok(None),
    }
    let Some(policy) =
        policy::effective_policy(&mut *tx, crate::venue::id(), &request.token_ticker).await?
    else {
        return Err(ExchangeError::CustodyDisabled);
    };
    if !recon_fresh(&mut tx, &policy, request.created_at).await? {
        return Err(ExchangeError::ReconHalt);
    }

    if tier == "hot"
        && signed_today(&mut tx, &policy.token_ticker, "hot")
            .await?
            .saturating_add(request.amount)
            > policy.hot_daily
    {
        withdrawals::set_status(&mut tx, &mut request, "awaiting_approval", Some("warm")).await?;
        tx.commit().await?;
        return Ok(None);
    }
    if tier == "warm"
        && signed_today(&mut tx, &policy.token_ticker, "warm")
            .await?
            .saturating_add(request.amount)
            > policy.warm_daily
    {
        return Err(ExchangeError::LimitExceeded);
    }

    let from = match addresses::operating_address(
        &mut *tx,
        crate::venue::id(),
        &policy.token_ticker,
        &tier,
    )
    .await?
    {
        Some(address) => address,
        None => {
            addresses::operating_address(&mut *tx, crate::venue::id(), &policy.token_ticker, "hot")
                .await?
                .ok_or(ExchangeError::CustodyIncomplete)?
        }
    };
    let nonce: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(nonce) + 1, 0) FROM withdrawal_attempts WHERE withdrawal_id = $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let attempt_id = withdrawal_attempt_id(id, nonce);
    let mut body = chain::withdrawal_body(
        attempt_id,
        &from,
        &request.destination,
        request.amount,
        policy.gas_atoms,
        nonce,
    );
    let material = SigningRequest {
        request_id: Uuid::new_v4(),
        subject_id: id,
        attempt_id,
        venue_id: crate::venue::id().to_string(),
        token: policy.token_ticker.clone(),
        tier: tier.clone(),
        from: from.clone(),
        destination: request.destination.clone(),
        amount: request.amount,
        gas: policy.gas_atoms,
        nonce,
        kind: SignKind::Withdrawal,
        body: body.clone(),
    };
    let signature = if policy.network == "sim" {
        signer.sign(&material).await?
    } else {
        let (signed, signature) = sign_on_chain(&mut tx, signer, &policy, material).await?;
        body = signed;
        signature
    };
    sqlx::query("INSERT INTO withdrawal_attempts (id, withdrawal_id, nonce, tx_body) VALUES ($1, $2, $3, $4)")
        .bind(attempt_id)
        .bind(id)
        .bind(nonce)
        .bind(&body)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO withdrawal_signatures (attempt_id, signature) VALUES ($1, $2)")
        .bind(attempt_id)
        .bind(&signature)
        .execute(&mut *tx)
        .await?;
    withdrawals::set_status(&mut tx, &mut request, "signed", None).await?;
    crate::assurance::insert_row(&mut *tx, "mpc", "sign", &id.to_string(), "signed", None).await?;
    tx.commit().await?;
    Ok(Some(SignedAttempt {
        attempt_id,
        withdrawal_id: id,
        nonce,
        tx_body: body,
        signature,
    }))
}

/// Sign one move between custody addresses. Only from a `hot` address; the destination must be a
/// custody address of the same asset and venue. Returns the body, existing or new.
pub async fn sign_wallet_transfer<S: HotSigner>(db: &Db, signer: &S, id: Uuid) -> Result<Vec<u8>> {
    let mut tx = db.begin_transaction().await?;
    let row = sqlx::query(
        r#"
        SELECT t.token_ticker, t.amount::TEXT AS amount, t.tx_body, t.created_at, t.approver_a, t.approver_b,
               f.address AS from_address, f.tier::TEXT AS from_tier,
               d.address AS to_address, d.venue_id AS to_venue, d.token_ticker AS to_token
        FROM wallet_transfers t
        JOIN custody_addresses f ON f.id = t.from_address_id
        JOIN custody_addresses d ON d.id = t.to_address_id
        WHERE t.id = $1 AND t.venue_id = $2
        FOR UPDATE OF t
        "#,
    )
    .bind(id)
    .bind(crate::venue::id())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ExchangeError::InvalidParameter {
        message: format!("unknown wallet transfer {id}"),
    })?;
    if let Some(body) = row.try_get::<Option<Vec<u8>>, _>("tx_body")? {
        return Ok(body);
    }
    if crate::assurance::signing_blocked() {
        return Err(ExchangeError::MpcUnavailable);
    }
    let token: String = row.try_get("token_ticker")?;
    let to_venue: String = row.try_get("to_venue")?;
    let to_token: String = row.try_get("to_token")?;
    if to_venue != crate::venue::id() || to_token != token {
        return Err(ExchangeError::AddressInvalid);
    }
    let approver_a: Uuid = row.try_get("approver_a")?;
    let approver_b: Uuid = row.try_get("approver_b")?;
    if approver_a == approver_b {
        return Err(ExchangeError::SelfApproval);
    }
    if row.try_get::<String, _>("from_tier")? != "hot" {
        return Err(ExchangeError::ColdRequired);
    }
    let policy = policy::effective_policy(&mut *tx, crate::venue::id(), &token)
        .await?
        .ok_or(ExchangeError::CustodyDisabled)?;
    if !recon_fresh(&mut tx, &policy, row.try_get("created_at")?).await? {
        return Err(ExchangeError::ReconHalt);
    }
    let amount = super::atoms(&row, "amount")?;
    let from: String = row.try_get("from_address")?;
    let to: String = row.try_get("to_address")?;
    let mut body = chain::wallet_transfer_body(id, &from, &to, amount);
    let material = SigningRequest {
        request_id: Uuid::new_v4(),
        subject_id: id,
        attempt_id: id,
        venue_id: crate::venue::id().to_string(),
        token: token.clone(),
        tier: "hot".to_string(),
        from: from.clone(),
        destination: to.clone(),
        amount,
        gas: 0,
        nonce: 0,
        kind: SignKind::WalletTransfer,
        body: body.clone(),
    };
    if policy.network == "sim" {
        let _signature = signer.sign(&material).await?;
    } else {
        body = sign_on_chain(&mut tx, signer, &policy, material).await?.0;
    }
    sqlx::query("UPDATE wallet_transfers SET tx_body = $2 WHERE id = $1")
        .bind(id)
        .bind(&body)
        .execute(&mut *tx)
        .await?;
    crate::assurance::insert_row(&mut *tx, "mpc", "sign", &id.to_string(), "signed", None).await?;
    tx.commit().await?;
    Ok(body)
}

/// One signer pass: every `approved` hot or warm request, then every unsigned wallet transfer.
/// A request refused for a halt or a cap stays where it is; the next pass tries again.
pub async fn sign_ready<S: HotSigner>(db: &Db, signer: &S) -> Result<Vec<SignedAttempt>> {
    if crate::assurance::signing_blocked() {
        log::warn!("signing paused");
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM withdrawal_requests
         WHERE venue_id = $1 AND status = 'approved' AND tier IN ('hot', 'warm') ORDER BY created_at",
    )
    .bind(crate::venue::id())
    .fetch_all(&db.postgres)
    .await?;
    let mut signed = Vec::new();
    for id in ids {
        match sign_withdrawal(db, signer, id).await {
            Ok(Some(attempt)) => signed.push(attempt),
            Ok(None) => {}
            Err(
                error @ (ExchangeError::ReconHalt
                | ExchangeError::LimitExceeded
                | ExchangeError::ColdRequired
                | ExchangeError::CustodyIncomplete
                | ExchangeError::MpcUnavailable),
            ) => {
                log::warn!("withdrawal {id} not signed: {error}");
            }
            Err(error) => return Err(error),
        }
    }
    let transfers: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM wallet_transfers WHERE venue_id = $1 AND tx_body IS NULL ORDER BY created_at",
    )
    .bind(crate::venue::id())
    .fetch_all(&db.postgres)
    .await?;
    for id in transfers {
        match sign_wallet_transfer(db, signer, id).await {
            Ok(_) => {}
            Err(
                error @ (ExchangeError::ReconHalt
                | ExchangeError::ColdRequired
                | ExchangeError::AddressInvalid
                | ExchangeError::CustodyIncomplete
                | ExchangeError::InvalidAmount
                | ExchangeError::MpcUnavailable),
            ) => {
                log::warn!("wallet transfer {id} not signed: {error}");
            }
            Err(error) => return Err(error),
        }
    }
    Ok(signed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attempt_id_is_stable_for_the_same_nonce() {
        let id = Uuid::new_v4();
        assert_eq!(withdrawal_attempt_id(id, 0), withdrawal_attempt_id(id, 0));
        assert_ne!(withdrawal_attempt_id(id, 0), withdrawal_attempt_id(id, 1));
    }

    #[test]
    fn key_file_inside_the_worktree_is_refused() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        match KeyFileSigner::load(&path) {
            Err(ExchangeError::Internal(message)) => assert!(message.contains("worktree")),
            Err(other) => panic!("expected an internal error, got {other}"),
            Ok(_) => panic!("a key file inside the worktree was accepted"),
        }
    }
}
