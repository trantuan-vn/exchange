//! Public derivation below the MPC cluster key. Only public points live here.
//!
//! Child point = cluster point + tweak * G, where the tweak hashes the cluster point, venue,
//! token and path. The cluster signs for a child by adding the same tweak to its shares.

use k256::elliptic_curve::bigint::U256;
use k256::elliptic_curve::ff::PrimeField;
use k256::elliptic_curve::group::{Group, GroupEncoding};
use k256::elliptic_curve::ops::Reduce;
use k256::elliptic_curve::sec1::ToEncodedPoint;
use k256::{ProjectivePoint, Scalar};
use sha2::{Digest, Sha256};
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use crate::db::Db;
use crate::errors::{ExchangeError, Result};

pub const TIERS: [&str; 4] = ["hot", "warm", "cold", "treasury"];

/// Where a key sits below the cluster key of one token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyPath {
    Tier(&'static str),
    Deposit { account: Uuid, index: u32 },
}

impl KeyPath {
    pub fn tier(name: &str) -> Option<Self> {
        TIERS
            .iter()
            .find(|tier| **tier == name)
            .map(|t| Self::Tier(t))
    }

    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split('/').collect();
        let path = match parts.as_slice() {
            ["tier", name] => Self::tier(name)?,
            ["deposit", account, index] => Self::Deposit {
                account: Uuid::parse_str(account).ok()?,
                index: index.parse().ok()?,
            },
            _ => return None,
        };
        (path.to_string() == text).then_some(path)
    }

    /// Tier whose liquidity this key holds.
    pub fn pool(&self) -> &'static str {
        match self {
            Self::Tier(tier) => tier,
            Self::Deposit { .. } => "hot",
        }
    }
}

impl std::fmt::Display for KeyPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tier(tier) => write!(f, "tier/{tier}"),
            Self::Deposit { account, index } => write!(f, "deposit/{account}/{index}"),
        }
    }
}

/// `secret' = (negate ? -secret : secret) + offset`. Public knowledge.
#[derive(Debug, Clone, Copy)]
pub struct Tweak {
    pub negate: bool,
    pub offset: Scalar,
}

impl Tweak {
    pub fn apply(&self, point: &ProjectivePoint) -> ProjectivePoint {
        let base = if self.negate { -*point } else { *point };
        base + ProjectivePoint::GENERATOR * self.offset
    }

    pub fn then_add(self, more: Scalar) -> Self {
        Self {
            negate: self.negate,
            offset: self.offset + more,
        }
    }

    pub fn then_negate(self) -> Self {
        Self {
            negate: !self.negate,
            offset: -self.offset,
        }
    }

    /// Make the resulting point have an even y.
    pub fn even(self, master: &ProjectivePoint) -> Self {
        if is_odd(&self.apply(master)) {
            self.then_negate()
        } else {
            self
        }
    }
}

pub fn child_tweak(master: &ProjectivePoint, venue: &str, token: &str, path: &KeyPath) -> Tweak {
    let mut hasher = Sha256::new();
    hasher.update(b"custody-child-v1");
    hasher.update(compressed(master));
    for part in [venue, token, path.to_string().as_str()] {
        hasher.update((part.len() as u32).to_be_bytes());
        hasher.update(part.as_bytes());
    }
    Tweak {
        negate: false,
        offset: reduce(&hasher.finalize()),
    }
}

pub fn reduce(bytes: &[u8]) -> Scalar {
    <Scalar as Reduce<U256>>::reduce_bytes((&<[u8; 32]>::try_from(bytes).expect("32 bytes")).into())
}

pub fn tagged_hash(tag: &str, parts: &[&[u8]]) -> [u8; 32] {
    let tag_hash = Sha256::digest(tag.as_bytes());
    let mut hasher = Sha256::new();
    hasher.update(tag_hash);
    hasher.update(tag_hash);
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

pub fn decode_point(bytes: &[u8]) -> Option<ProjectivePoint> {
    if bytes.len() != 33 {
        return None;
    }
    let point: ProjectivePoint = Option::from(ProjectivePoint::from_bytes(
        (&<[u8; 33]>::try_from(bytes).ok()?).into(),
    ))?;
    (!bool::from(point.is_identity())).then_some(point)
}

pub fn decode_scalar(bytes: &[u8]) -> Option<Scalar> {
    if bytes.len() != 32 {
        return None;
    }
    Option::from(Scalar::from_repr(<[u8; 32]>::try_from(bytes).ok()?.into()))
}

pub fn scalar_bytes(scalar: &Scalar) -> [u8; 32] {
    scalar.to_bytes().into()
}

pub fn compressed(point: &ProjectivePoint) -> Vec<u8> {
    point.to_affine().to_bytes().to_vec()
}

pub fn is_odd(point: &ProjectivePoint) -> bool {
    point.to_affine().to_bytes()[0] == 0x03
}

pub fn x_only(point: &ProjectivePoint) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&point.to_affine().to_bytes()[1..33]);
    out
}

pub fn uncompressed_xy(point: &ProjectivePoint) -> [u8; 64] {
    let encoded = point.to_affine().to_encoded_point(false);
    let mut out = [0u8; 64];
    out.copy_from_slice(&encoded.as_bytes()[1..65]);
    out
}

/// Record the cluster's public point. A different point for the same venue is refused, because
/// every issued address hangs off the first one.
pub async fn publish(db: &Db, public: &[u8]) -> Result<()> {
    if decode_point(public).is_none() {
        return Err(ExchangeError::Internal(
            "custody public key is not a secp256k1 point".to_string(),
        ));
    }
    sqlx::query(
        "INSERT INTO custody_public_keys (venue_id, public_key) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(crate::venue::id())
    .bind(public)
    .execute(&db.postgres)
    .await?;
    let stored = load(&db.postgres).await?;
    if stored.as_deref() != Some(public) {
        return Err(ExchangeError::Internal(
            "another custody public key is already recorded for this venue".to_string(),
        ));
    }
    Ok(())
}

pub async fn load<'e, E>(executor: E) -> Result<Option<Vec<u8>>>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(
        sqlx::query_scalar("SELECT public_key FROM custody_public_keys WHERE venue_id = $1")
            .bind(crate::venue::id())
            .fetch_optional(executor)
            .await?,
    )
}

pub async fn require<'e, E>(executor: E) -> Result<ProjectivePoint>
where
    E: Executor<'e, Database = Postgres>,
{
    let bytes = load(executor)
        .await?
        .ok_or(ExchangeError::CustodyIncomplete)?;
    decode_point(&bytes).ok_or(ExchangeError::CustodyIncomplete)
}
