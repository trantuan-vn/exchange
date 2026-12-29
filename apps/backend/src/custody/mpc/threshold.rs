//! 2-of-3 threshold Schnorr on secp256k1.
//!
//! This is the onshore adapter until an assessed engine is chosen (architecture 16.2).
//! It is not a certified production TSS stack. The dealer samples the secret once, writes
//! shares, and drops the secret. Signing never sends a share to the coordinator and never
//! interpolates the secret back together. One share is not the signing key.

use std::collections::HashMap;

use k256::elliptic_curve::bigint::U256;
use k256::elliptic_curve::ff::PrimeField;
use k256::elliptic_curve::group::GroupEncoding;
use k256::elliptic_curve::ops::Reduce;
use k256::{ProjectivePoint, Scalar};
use rand::rngs::OsRng;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const PARTICIPANTS: usize = 3;
pub const THRESHOLD: usize = 2;

pub fn threshold_holds() -> bool {
    THRESHOLD >= PARTICIPANTS / 2 + 1 && THRESHOLD >= 2 && THRESHOLD <= PARTICIPANTS
}

pub fn site_of(index: u8) -> Option<&'static str> {
    match index {
        1 => Some("vn-han-1"),
        2 => Some("vn-hcm-2"),
        3 => Some("vn-sgn-3"),
        _ => None,
    }
}

pub struct ShareBytes {
    pub index: u8,
    pub bytes: [u8; 32],
}

pub struct Deal {
    pub public: Vec<u8>,
    pub shares: Vec<ShareBytes>,
}

/// Sample a degree-1 polynomial and return the public point plus one share per index.
/// The secret scalar is not part of the return value.
pub fn deal() -> Deal {
    assert!(threshold_holds());
    let mut rng = OsRng;
    let mut secret = Scalar::generate_vartime(&mut rng);
    let mut coeff = Scalar::generate_vartime(&mut rng);
    while bool::from(secret.is_zero()) {
        secret = Scalar::generate_vartime(&mut rng);
    }
    let public = ProjectivePoint::GENERATOR * secret;
    let mut shares = Vec::with_capacity(PARTICIPANTS);
    for index in 1u8..=PARTICIPANTS as u8 {
        let x = Scalar::from(u64::from(index));
        let share = secret.add(&coeff.mul(&x));
        shares.push(ShareBytes {
            index,
            bytes: scalar_bytes(&share),
        });
    }
    secret = Scalar::ZERO;
    coeff = Scalar::ZERO;
    let _ = (secret, coeff);
    Deal {
        public: point_bytes(&public),
        shares,
    }
}

struct Session {
    request_id: Uuid,
    k: Scalar,
    body: Vec<u8>,
    set: Vec<u8>,
}

pub struct ParticipantNode {
    index: u8,
    share: Scalar,
    public: ProjectivePoint,
    session: Option<Session>,
    ceremony: Option<super::ceremony::Session>,
    pub up: bool,
}

impl ParticipantNode {
    pub fn open(share: &ShareBytes, public: &[u8]) -> Option<Self> {
        let point = decode_point(public)?;
        if point == ProjectivePoint::IDENTITY {
            return None;
        }
        let scalar = decode_scalar(&share.bytes)?;
        if bool::from(scalar.is_zero()) {
            return None;
        }
        if site_of(share.index).is_none() {
            return None;
        }
        Some(Self {
            index: share.index,
            share: scalar,
            public: point,
            session: None,
            ceremony: None,
            up: true,
        })
    }

    pub fn index(&self) -> u8 {
        self.index
    }

    pub fn site(&self) -> &'static str {
        site_of(self.index).unwrap_or("invalid")
    }

    /// This participant's additive part of the secret within `set`. Stays inside the process.
    pub(super) fn additive_share(&self, set: &[u8]) -> Option<(Scalar, ProjectivePoint)> {
        if !self.up || !valid_set(set, self.index) {
            return None;
        }
        Some((lagrange(self.index, set)? * self.share, self.public))
    }

    pub fn ceremony_start(
        &mut self,
        id: Uuid,
        set: &[u8],
        venue: &str,
        token: &str,
        body: &[u8],
    ) -> Option<Vec<u8>> {
        let (session, first) = super::ceremony::start(self, id, set, venue, token, body)?;
        self.ceremony = Some(session);
        Some(first)
    }

    pub fn ceremony_next(&mut self, id: Uuid, message: &[u8]) -> Option<Vec<u8>> {
        let mut session = self.ceremony.take()?;
        if session.id != id || !self.up {
            return None;
        }
        let out = session.next(message)?;
        self.ceremony = Some(session);
        Some(out)
    }

    /// Round 1. Stores a fresh nonce and returns the commitment point. The nonce stays here.
    pub fn commit(&mut self, request_id: Uuid, set: &[u8], body: &[u8]) -> Option<Vec<u8>> {
        if !self.up || !valid_set(set, self.index) || body.is_empty() || body.len() > 4096 {
            return None;
        }
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.request_id == request_id && session.set == set)
        {
            return None;
        }
        let mut rng = OsRng;
        let mut k = Scalar::generate_vartime(&mut rng);
        while bool::from(k.is_zero()) {
            k = Scalar::generate_vartime(&mut rng);
        }
        let commitment = ProjectivePoint::GENERATOR * k;
        self.session = Some(Session {
            request_id,
            k,
            body: body.to_vec(),
            set: set.to_vec(),
        });
        Some(point_bytes(&commitment))
    }

    /// Round 2. Recomputes the challenge from the combined point and the body stored at commit.
    pub fn partial(&mut self, request_id: Uuid, set: &[u8], combined_r: &[u8]) -> Option<Vec<u8>> {
        let session = self.session.take()?;
        if session.request_id != request_id || session.set != set || !self.up {
            return None;
        }
        let r = decode_point(combined_r)?;
        if r == ProjectivePoint::IDENTITY {
            return None;
        }
        let e = challenge(&r, &self.public, &session.body);
        if bool::from(e.is_zero()) {
            return None;
        }
        let lambda = lagrange(self.index, set)?;
        let z = session.k.add(&e.mul(&lambda).mul(&self.share));
        Some(scalar_bytes(&z).to_vec())
    }
}

pub fn combined_commitment(commitments: &[(u8, Vec<u8>)]) -> Option<Vec<u8>> {
    let mut r = ProjectivePoint::IDENTITY;
    for (_, bytes) in commitments {
        r += decode_point(bytes)?;
    }
    if r == ProjectivePoint::IDENTITY {
        None
    } else {
        Some(point_bytes(&r))
    }
}

pub fn verify(public: &[u8], body: &[u8], signature: &[u8]) -> bool {
    if signature.len() != 65 || body.is_empty() {
        return false;
    }
    let Some(public) = decode_point(public) else {
        return false;
    };
    let Some(r) = decode_point(&signature[..33]) else {
        return false;
    };
    let Some(z) = decode_scalar_any(&signature[33..]) else {
        return false;
    };
    if r == ProjectivePoint::IDENTITY || public == ProjectivePoint::IDENTITY {
        return false;
    }
    let e = challenge(&r, &public, body);
    if bool::from(e.is_zero()) {
        return false;
    }
    let lhs = ProjectivePoint::GENERATOR * z;
    let rhs = r + (public * e);
    lhs == rhs
}

/// Combine a full threshold of commitments and partials. Returns a signature only when the
/// equation holds. A shorter set is refused here, so one participant cannot finish a signature.
pub fn combine(
    public: &[u8],
    body: &[u8],
    set: &[u8],
    commitments: &[(u8, Vec<u8>)],
    partials: &[(u8, Vec<u8>)],
) -> Option<Vec<u8>> {
    if set.len() != THRESHOLD || !set.iter().all(|index| site_of(*index).is_some()) {
        return None;
    }
    let mut seen = HashMap::new();
    for index in set {
        if seen.insert(*index, ()).is_some() {
            return None;
        }
    }
    let public_point = decode_point(public)?;
    let mut r = ProjectivePoint::IDENTITY;
    for index in set {
        let bytes = commitments.iter().find(|(i, _)| i == index)?.1.as_slice();
        r += decode_point(bytes)?;
    }
    if r == ProjectivePoint::IDENTITY {
        return None;
    }
    let e = challenge(&r, &public_point, body);
    if bool::from(e.is_zero()) {
        return None;
    }
    let mut z = Scalar::ZERO;
    for index in set {
        let bytes = partials.iter().find(|(i, _)| i == index)?.1.as_slice();
        let part = decode_scalar_any(bytes)?;
        z = z.add(&part);
    }
    let signature = signature_bytes(&r, &z);
    verify(public, body, &signature).then_some(signature)
}

/// Run commit and partial on the nodes named by `set`. Nodes outside the set are not asked.
#[cfg(any(test, feature = "mpc-test"))]
pub fn sign_set(
    nodes: &mut [ParticipantNode],
    request_id: Uuid,
    body: &[u8],
    set: &[u8],
) -> Option<(Vec<u8>, Vec<String>)> {
    if set.len() != THRESHOLD {
        return None;
    }
    let public = point_bytes(&nodes.first()?.public);
    let mut commitments = Vec::new();
    for index in set {
        let node = nodes
            .iter_mut()
            .find(|node| node.index == *index && node.up)?;
        let point = node.commit(request_id, set, body)?;
        commitments.push((*index, point));
    }
    let mut r = ProjectivePoint::IDENTITY;
    for (_, bytes) in &commitments {
        r += decode_point(bytes)?;
    }
    let combined = point_bytes(&r);
    let mut partials = Vec::new();
    let mut sites = Vec::new();
    for index in set {
        let node = nodes.iter_mut().find(|node| node.index == *index)?;
        let part = node.partial(request_id, set, &combined)?;
        partials.push((*index, part));
        sites.push(node.site().to_string());
    }
    let signature = combine(&public, body, set, &commitments, &partials)?;
    Some((signature, sites))
}

fn valid_set(set: &[u8], index: u8) -> bool {
    set.len() == THRESHOLD
        && set.contains(&index)
        && set.iter().all(|item| site_of(*item).is_some())
        && set.iter().filter(|item| **item == index).count() == 1
}

fn lagrange(index: u8, set: &[u8]) -> Option<Scalar> {
    let mut num = Scalar::ONE;
    let mut den = Scalar::ONE;
    let xi = Scalar::from(u64::from(index));
    for &other in set {
        if other == index {
            continue;
        }
        let xj = Scalar::from(u64::from(other));
        num = num.mul(&xj);
        let diff = xj.sub(&xi);
        if bool::from(diff.is_zero()) {
            return None;
        }
        den = den.mul(&diff);
    }
    let inverse = den.invert().into_option()?;
    Some(num.mul(&inverse))
}

fn challenge(r: &ProjectivePoint, public: &ProjectivePoint, body: &[u8]) -> Scalar {
    let mut hasher = Sha256::new();
    hasher.update(AsRef::<[u8]>::as_ref(&r.to_bytes()));
    hasher.update(AsRef::<[u8]>::as_ref(&public.to_bytes()));
    hasher.update((body.len() as u64).to_be_bytes());
    hasher.update(body);
    let digest = hasher.finalize();
    let bytes = k256::FieldBytes::from_slice(&digest);
    <Scalar as Reduce<U256>>::reduce_bytes(bytes)
}

fn signature_bytes(r: &ProjectivePoint, z: &Scalar) -> Vec<u8> {
    let mut out = Vec::with_capacity(65);
    out.extend_from_slice(AsRef::<[u8]>::as_ref(&r.to_bytes()));
    out.extend_from_slice(z.to_bytes().as_ref());
    out
}

fn point_bytes(point: &ProjectivePoint) -> Vec<u8> {
    AsRef::<[u8]>::as_ref(&point.to_bytes()).to_vec()
}

fn scalar_bytes(scalar: &Scalar) -> [u8; 32] {
    let encoded = scalar.to_bytes();
    let mut out = [0u8; 32];
    out.copy_from_slice(encoded.as_ref());
    out
}

fn decode_point(bytes: &[u8]) -> Option<ProjectivePoint> {
    if bytes.len() != 33 {
        return None;
    }
    let compressed = *k256::CompressedPoint::from_slice(bytes);
    ProjectivePoint::from_bytes(&compressed).into_option()
}

fn decode_scalar(bytes: &[u8]) -> Option<Scalar> {
    let scalar = decode_scalar_any(bytes)?;
    if bool::from(scalar.is_zero()) {
        None
    } else {
        Some(scalar)
    }
}

fn decode_scalar_any(bytes: &[u8]) -> Option<Scalar> {
    if bytes.len() != 32 {
        return None;
    }
    let encoded = *k256::FieldBytes::from_slice(bytes);
    Scalar::from_repr(encoded).into_option()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_is_two_of_three() {
        assert!(threshold_holds());
        assert_eq!(PARTICIPANTS / 2 + 1, THRESHOLD);
    }

    #[test]
    fn one_share_is_not_the_signing_key_and_two_nodes_verify() {
        let dealt = deal();
        assert_eq!(dealt.shares.len(), 3);
        for share in &dealt.shares {
            let scalar = decode_scalar(&share.bytes).expect("share");
            let alone = point_bytes(&(ProjectivePoint::GENERATOR * scalar));
            assert_ne!(alone, dealt.public);
        }
        let mut nodes = open_all(&dealt);
        let body = b"sim:attempt:from:dest:5:10:0";
        let request = Uuid::new_v4();
        assert!(sign_set(&mut nodes, request, body, &[1]).is_none());
        let (signature, sites) =
            sign_set(&mut nodes, Uuid::new_v4(), body, &[2, 3]).expect("2-of-3");
        assert_eq!(sites, vec!["vn-hcm-2".to_string(), "vn-sgn-3".to_string()]);
        assert!(verify(&dealt.public, body, &signature));
        assert!(!verify(&dealt.public, b"sim:other", &signature));
        let rendered = hex::encode(&signature);
        for share in &dealt.shares {
            assert!(!rendered.contains(&hex::encode(share.bytes)));
        }
    }

    #[test]
    fn a_single_partial_does_not_verify() {
        let dealt = deal();
        let mut nodes = open_all(&dealt);
        let body = b"sim:one-partial";
        let set = [1u8, 2];
        let request = Uuid::new_v4();
        let first = nodes[0].commit(request, &set, body).expect("commitment");
        let signature = combine(
            &dealt.public,
            body,
            &[1],
            &[(1, first)],
            &[(1, vec![1u8; 32])],
        );
        assert!(signature.is_none());
    }

    fn open_all(dealt: &Deal) -> Vec<ParticipantNode> {
        dealt
            .shares
            .iter()
            .map(|share| ParticipantNode::open(share, &dealt.public).expect("node"))
            .collect()
    }
}
