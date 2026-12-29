//! Two-party signing for real chains on the same Shamir shares as [`super::threshold`].
//!
//! BIP340 for taproot and recoverable ECDSA for EVM. Each participant derives the digests and
//! tweaks from the envelope itself. The coordinator only relays messages between the two
//! participants and assembles the result; no share and no nonce leaves a participant.
//!
//! Like the rest of this adapter, the ECDSA rounds assume participants follow the protocol. It
//! is a lab engine, not an assessed production TSS stack.

use k256::elliptic_curve::ff::Field;
use k256::elliptic_curve::group::Group;
use k256::{ProjectivePoint, Scalar};
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::threshold::{self, ParticipantNode};
use crate::custody::adapter::envelope::{self, Envelope, Scheme, SignJob};
use crate::custody::adapter::keys;

pub const MAX_BODY: usize = 16 * 1024;

/// Jobs of an envelope, refusing any source outside the hot and warm pools.
pub fn jobs(public: &[u8], venue: &str, token: &str, body: &[u8]) -> Option<Vec<SignJob>> {
    if body.len() > MAX_BODY {
        return None;
    }
    let envelope = Envelope::decode(body)?;
    if envelope
        .source_paths()?
        .iter()
        .any(|path| !matches!(path.pool(), "hot" | "warm"))
    {
        return None;
    }
    envelope.jobs(public, venue, token)
}

/// Verify a signature of either body kind.
pub fn verify(public: &[u8], venue: &str, token: &str, body: &[u8], signature: &[u8]) -> bool {
    if Envelope::is_envelope(body) {
        jobs(public, venue, token, body).is_some_and(|jobs| envelope::verify_jobs(&jobs, signature))
    } else {
        threshold::verify(public, body, signature)
    }
}

/// Number of exchanges after the opening message.
pub fn rounds(jobs: &[SignJob]) -> usize {
    match jobs.first().map(|job| job.scheme) {
        Some(Scheme::Ecdsa) => 4,
        _ => 2,
    }
}

fn random() -> Scalar {
    loop {
        let value = Scalar::random(&mut OsRng);
        if !bool::from(value.is_zero()) {
            return value;
        }
    }
}

fn hash(label: &str, parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"custody-ceremony-v1");
    hasher.update((label.len() as u32).to_be_bytes());
    hasher.update(label.as_bytes());
    for part in parts {
        hasher.update((part.len() as u32).to_be_bytes());
        hasher.update(part);
    }
    hasher.finalize().into()
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Some(head)
    }
    fn word(&mut self) -> Option<[u8; 32]> {
        self.take(32)?.try_into().ok()
    }
    fn point(&mut self) -> Option<ProjectivePoint> {
        keys::decode_point(self.take(33)?)
    }
    fn scalar(&mut self) -> Option<Scalar> {
        keys::decode_scalar(self.take(32)?)
    }
    fn end(self) -> Option<()> {
        self.0.is_empty().then_some(())
    }
}

fn sum(a: ProjectivePoint, b: ProjectivePoint) -> Option<ProjectivePoint> {
    let total = a + b;
    (!bool::from(total.is_identity())).then_some(total)
}

struct Side {
    session: [u8; 16],
    me: u8,
    peer: u8,
}

impl Side {
    fn commit(&self, who: u8, data: &[u8]) -> [u8; 32] {
        hash("commit", &[&self.session, &[who], data])
    }
}

pub struct Session {
    pub id: Uuid,
    round: usize,
    state: State,
}

enum State {
    Schnorr(Schnorr),
    Ecdsa(Box<Ecdsa>),
}

/// Open a session on one participant.
pub fn start(
    node: &ParticipantNode,
    id: Uuid,
    set: &[u8],
    venue: &str,
    token: &str,
    body: &[u8],
) -> Option<(Session, Vec<u8>)> {
    let (additive, public) = node.additive_share(set)?;
    let jobs = jobs(&keys::compressed(&public), venue, token, body)?;
    let me = node.index();
    let peer = *set.iter().find(|i| **i != me)?;
    let share = |job: &SignJob| {
        let base = if job.tweak.negate {
            -additive
        } else {
            additive
        };
        if me < peer {
            base + job.tweak.offset
        } else {
            base
        }
    };
    let side = Side {
        session: *id.as_bytes(),
        me,
        peer,
    };
    let (state, first) = match jobs.first()?.scheme {
        Scheme::Bip340 => {
            let shares = jobs.iter().map(share).collect();
            let (state, first) = Schnorr::start(side, jobs, shares);
            (State::Schnorr(state), first)
        }
        Scheme::Ecdsa => {
            let [job] = <[SignJob; 1]>::try_from(jobs).ok()?;
            let x = share(&job);
            let (state, first) = Ecdsa::start(side, job, x);
            (State::Ecdsa(Box::new(state)), first)
        }
    };
    Some((
        Session {
            id,
            round: 0,
            state,
        },
        first,
    ))
}

impl Session {
    /// Consume the peer's message of the previous round and answer.
    pub fn next(&mut self, peer: &[u8]) -> Option<Vec<u8>> {
        self.round += 1;
        let mut input = Reader(peer);
        let out = match &mut self.state {
            State::Schnorr(state) => state.next(self.round, &mut input)?,
            State::Ecdsa(state) => state.next(self.round, &mut input)?,
        };
        input.end()?;
        Some(out)
    }
}

// ---------------------------------------------------------------- BIP340

struct Schnorr {
    side: Side,
    jobs: Vec<SignJob>,
    shares: Vec<Scalar>,
    nonces: Vec<Scalar>,
    mine: Vec<u8>,
    peer_commit: [u8; 32],
}

impl Schnorr {
    fn start(side: Side, jobs: Vec<SignJob>, shares: Vec<Scalar>) -> (Self, Vec<u8>) {
        let nonces: Vec<Scalar> = jobs.iter().map(|_| random()).collect();
        let mine: Vec<u8> = nonces
            .iter()
            .flat_map(|k| keys::compressed(&(ProjectivePoint::GENERATOR * k)))
            .collect();
        let first = side.commit(side.me, &mine).to_vec();
        (
            Self {
                side,
                jobs,
                shares,
                nonces,
                mine,
                peer_commit: [0; 32],
            },
            first,
        )
    }

    fn next(&mut self, round: usize, input: &mut Reader) -> Option<Vec<u8>> {
        match round {
            1 => {
                self.peer_commit = input.word()?;
                Some(self.mine.clone())
            }
            2 => {
                let theirs = input.take(33 * self.jobs.len())?;
                if self.side.commit(self.side.peer, theirs) != self.peer_commit {
                    return None;
                }
                let mut out = Vec::with_capacity(65 * self.jobs.len());
                for (i, job) in self.jobs.iter().enumerate() {
                    let mut k = self.nonces[i];
                    let r = sum(
                        ProjectivePoint::GENERATOR * k,
                        keys::decode_point(&theirs[33 * i..33 * (i + 1)])?,
                    )?;
                    if keys::is_odd(&r) {
                        k = -k;
                    }
                    let rx = keys::x_only(&r);
                    let e = keys::reduce(&keys::tagged_hash(
                        "BIP0340/challenge",
                        &[&rx, &keys::x_only(&job.public), &job.digest],
                    ));
                    out.extend_from_slice(&keys::compressed(&r));
                    out.extend_from_slice(&keys::scalar_bytes(&(k + e * self.shares[i])));
                }
                Some(out)
            }
            _ => None,
        }
    }
}

// ---------------------------------------------------------------- ECDSA

const BASE: usize = 128;

fn bit(word: &[u8; 32], i: usize) -> bool {
    (word[31 - i / 8] >> (i % 8)) & 1 == 1
}

fn xor(a: &[u8; 32], b: &[u8; 32]) -> [u8; 32] {
    std::array::from_fn(|i| a[i] ^ b[i])
}

/// Row `i` of a 128-column matrix.
fn row(columns: &[[u8; 32]], i: usize) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (j, column) in columns.iter().enumerate() {
        if bit(column, i) {
            out[j / 8] |= 1 << (j % 8);
        }
    }
    out
}

fn expand(seed: &[u8; 32]) -> [u8; 32] {
    hash("prg", &[seed])
}

fn pad(context: &[u8], i: usize, label: u8, key: &[u8; 16]) -> Scalar {
    keys::reduce(&hash(
        "pad",
        &[context, &(i as u32).to_be_bytes(), &[label], key],
    ))
}

/// GG18-style signing: k and gamma are additive shares, and the cross products go through
/// correlated oblivious transfer (Chou-Orlandi base OT extended with IKNP).
///
/// In each direction the sender holds (k, x) and the receiver holds gamma.
struct Ecdsa {
    side: Side,
    job: SignJob,
    x: Scalar,
    k: Scalar,
    gamma: Scalar,
    gamma_bits: [u8; 32],
    peer_commit: [u8; 32],
    r_point: ProjectivePoint,
    // As receiver of products: base-OT sender, then extension receiver.
    base_secret: Scalar,
    base_point: ProjectivePoint,
    peer_base: ProjectivePoint,
    received: Vec<[u8; 32]>,
    // As sender of products: base-OT receiver, then extension sender.
    choices: [u8; 16],
    choice_secrets: Vec<Scalar>,
    delta: Scalar,
    cross: Scalar,
}

fn context(session: &[u8; 16], sender: u8) -> Vec<u8> {
    [session.as_slice(), &[sender]].concat()
}

fn base_seed(context: &[u8], j: usize, shared: &ProjectivePoint) -> [u8; 32] {
    hash("base", &[context, &[j as u8], &keys::compressed(shared)])
}

fn chosen(choices: &[u8; 16], j: usize) -> bool {
    (choices[j / 8] >> (j % 8)) & 1 == 1
}

impl Ecdsa {
    fn start(side: Side, job: SignJob, x: Scalar) -> (Self, Vec<u8>) {
        let k = random();
        let gamma = random();
        let base_secret = random();
        let base_point = ProjectivePoint::GENERATOR * base_secret;
        let mut choices = [0u8; 16];
        OsRng.fill_bytes(&mut choices);
        let mut first = side
            .commit(
                side.me,
                &keys::compressed(&(ProjectivePoint::GENERATOR * k)),
            )
            .to_vec();
        first.extend(keys::compressed(&base_point));
        (
            Self {
                side,
                job,
                x,
                k,
                gamma,
                gamma_bits: keys::scalar_bytes(&gamma),
                peer_commit: [0; 32],
                r_point: ProjectivePoint::IDENTITY,
                base_secret,
                base_point,
                peer_base: ProjectivePoint::IDENTITY,
                received: Vec::new(),
                choices,
                choice_secrets: (0..BASE).map(|_| random()).collect(),
                delta: k * gamma,
                cross: x * gamma,
            },
            first,
        )
    }

    fn r(&self) -> Option<Scalar> {
        // Refuse the rare x >= n, whose recovery id Ethereum does not carry.
        keys::decode_scalar(&keys::x_only(&self.r_point)).filter(|r| !bool::from(r.is_zero()))
    }

    fn next(&mut self, round: usize, input: &mut Reader) -> Option<Vec<u8>> {
        let sending = context(&self.side.session, self.side.me);
        let receiving = context(&self.side.session, self.side.peer);
        let mut out = Vec::new();
        match round {
            1 => {
                self.peer_commit = input.word()?;
                self.peer_base = input.point()?;
                out.extend(keys::compressed(&(ProjectivePoint::GENERATOR * self.k)));
                for (j, secret) in self.choice_secrets.iter().enumerate() {
                    let mut b = ProjectivePoint::GENERATOR * secret;
                    if chosen(&self.choices, j) {
                        b += self.peer_base;
                    }
                    out.extend(keys::compressed(&b));
                }
            }
            2 => {
                let theirs = input.point()?;
                if self.side.commit(self.side.peer, &keys::compressed(&theirs)) != self.peer_commit
                {
                    return None;
                }
                self.r_point = sum(ProjectivePoint::GENERATOR * self.k, theirs)?;
                self.r()?;
                let offset = self.base_point * self.base_secret;
                for j in 0..BASE {
                    let shared = input.point()? * self.base_secret;
                    let t = expand(&base_seed(&receiving, j, &shared));
                    let other = expand(&base_seed(&receiving, j, &(shared - offset)));
                    out.extend_from_slice(&xor(&xor(&t, &other), &self.gamma_bits));
                    self.received.push(t);
                }
            }
            3 => {
                let mut columns = Vec::with_capacity(BASE);
                for (j, secret) in self.choice_secrets.iter().enumerate() {
                    let u = input.word()?;
                    let q = expand(&base_seed(&sending, j, &(self.peer_base * secret)));
                    columns.push(if chosen(&self.choices, j) {
                        xor(&q, &u)
                    } else {
                        q
                    });
                }
                let mut weight = Scalar::ONE;
                for i in 0..256 {
                    let q0 = row(&columns, i);
                    let q1: [u8; 16] = std::array::from_fn(|b| q0[b] ^ self.choices[b]);
                    for (label, (a, acc)) in [(self.k, &mut self.delta), (self.x, &mut self.cross)]
                        .into_iter()
                        .enumerate()
                    {
                        let t0 = pad(&sending, i, label as u8, &q0);
                        let t1 = pad(&sending, i, label as u8, &q1);
                        out.extend_from_slice(&keys::scalar_bytes(&(t0 + a - t1)));
                        *acc -= t0 * weight;
                    }
                    weight = weight.double();
                }
            }
            4 => {
                let mut weight = Scalar::ONE;
                for i in 0..256 {
                    let t = row(&self.received, i);
                    let one = bit(&self.gamma_bits, i);
                    for (label, acc) in [&mut self.delta, &mut self.cross].into_iter().enumerate() {
                        let correction = input.scalar()?;
                        let mut got = pad(&receiving, i, label as u8, &t);
                        if one {
                            got += correction;
                        }
                        *acc += got * weight;
                    }
                    weight = weight.double();
                }
                let sigma = self.gamma * keys::reduce(&self.job.digest) + self.r()? * self.cross;
                out.extend(keys::compressed(&self.r_point));
                out.extend_from_slice(&keys::scalar_bytes(&self.delta));
                out.extend_from_slice(&keys::scalar_bytes(&sigma));
            }
            _ => return None,
        }
        Some(out)
    }
}

/// Assemble and verify the signature from the last message of each participant.
pub fn finish(jobs: &[SignJob], left: &[u8], right: &[u8]) -> Option<Vec<u8>> {
    let (mut a, mut b) = (Reader(left), Reader(right));
    let mut signature = Vec::new();
    match jobs.first()?.scheme {
        Scheme::Bip340 => {
            for _ in jobs {
                let r = a.point()?;
                if r != b.point()? {
                    return None;
                }
                signature.extend_from_slice(&keys::x_only(&r));
                signature.extend_from_slice(&keys::scalar_bytes(&(a.scalar()? + b.scalar()?)));
            }
        }
        Scheme::Ecdsa => {
            let point = a.point()?;
            if point != b.point()? {
                return None;
            }
            let delta = a.scalar()? + b.scalar()?;
            let sigma = a.scalar()? + b.scalar()?;
            let inverse: Scalar = Option::from(delta.invert())?;
            let r = keys::decode_scalar(&keys::x_only(&point))?;
            let mut s = sigma * inverse;
            let mut v = u8::from(keys::is_odd(&point));
            let raw = k256::ecdsa::Signature::from_scalars(r.to_bytes(), s.to_bytes()).ok()?;
            if raw.normalize_s().is_some() {
                s = -s;
                v ^= 1;
            }
            signature.extend_from_slice(&keys::scalar_bytes(&r));
            signature.extend_from_slice(&keys::scalar_bytes(&s));
            signature.push(v);
        }
    }
    a.end()?;
    b.end()?;
    envelope::verify_jobs(jobs, &signature).then_some(signature)
}

#[cfg(any(test, feature = "mpc-test"))]
pub fn sign_set(
    nodes: &[ParticipantNode],
    venue: &str,
    token: &str,
    body: &[u8],
    set: &[u8],
) -> Option<(Vec<u8>, Vec<String>)> {
    let find = |i: usize| nodes.iter().find(|n| Some(&n.index()) == set.get(i));
    let (left, right) = (find(0)?, find(1)?);
    let id = Uuid::new_v4();
    let (mut a, mut from_a) = start(left, id, set, venue, token, body)?;
    let (mut b, mut from_b) = start(right, id, set, venue, token, body)?;
    let (_, public) = left.additive_share(set)?;
    let jobs = jobs(&keys::compressed(&public), venue, token, body)?;
    for _ in 0..rounds(&jobs) {
        let next_a = a.next(&from_b)?;
        from_b = b.next(&from_a)?;
        from_a = next_a;
    }
    Some((
        finish(&jobs, &from_a, &from_b)?,
        vec![left.site().to_string(), right.site().to_string()],
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::custody::adapter::envelope::{Funding, Input};
    use crate::custody::adapter::keys::KeyPath;
    use crate::custody::adapter::{Declaration, Family};

    /// An envelope spending from `from` to an outside address.
    pub fn sample(public: &[u8], declaration: &Declaration, from: &str, id: Uuid) -> Envelope {
        let master = keys::decode_point(public).unwrap();
        let path = KeyPath::parse(from).unwrap();
        let outside = ProjectivePoint::GENERATOR * Scalar::from(99u64);
        let (funding, fee) = match declaration.family {
            Family::Bitcoin => (
                Funding::Bitcoin {
                    inputs: (0..2)
                        .map(|vout| Input {
                            txid: "ab".repeat(32),
                            vout,
                            value: 60_000,
                            path: from.to_string(),
                        })
                        .collect(),
                },
                1_000,
            ),
            _ => (Funding::Evm { nonce: 0 }, 100_000_000_000_000),
        };
        Envelope {
            network: declaration.family.as_str().into(),
            network_id: declaration.network_id.clone(),
            contract: declaration.contract.clone(),
            id,
            from: declaration.derive(&master, "vn", "BASE", &path).unwrap(),
            from_path: from.into(),
            to: declaration.address(&outside).unwrap(),
            to_path: None,
            amount: 50_000,
            fee,
            funding,
        }
    }

    fn nodes() -> (Vec<u8>, Vec<ParticipantNode>) {
        let dealt = threshold::deal();
        let nodes = dealt
            .shares
            .iter()
            .map(|s| ParticipantNode::open(s, &dealt.public).unwrap())
            .collect();
        (dealt.public, nodes)
    }

    fn check(declaration: Declaration, sets: &[[u8; 2]]) {
        let (public, nodes) = nodes();
        let envelope = sample(&public, &declaration, "tier/hot", Uuid::new_v4());
        let body = envelope.encode();
        for set in sets {
            let (signature, _) = sign_set(&nodes, "vn", "BASE", &body, set).expect("signs");
            assert!(verify(&public, "vn", "BASE", &body, &signature));
            assert!(!verify(&public, "vn", "OTHER", &body, &signature));
            let jobs = jobs(&public, "vn", "BASE", &body).unwrap();
            assert!(envelope.assemble(&jobs, &signature).is_some());
        }
        assert!(sign_set(&nodes, "vn", "BASE", &body, &[1]).is_none());
        let cold = sample(&public, &declaration, "tier/cold", Uuid::new_v4()).encode();
        assert!(sign_set(&nodes, "vn", "BASE", &cold, &[1, 2]).is_none());
    }

    #[test]
    fn bip340_threshold_signatures() {
        let d = Declaration::parse("bitcoin", "bitcoin-regtest", None).unwrap();
        check(d, &[[1, 2], [2, 3], [3, 1]]);
    }

    #[test]
    fn ecdsa_threshold_signatures() {
        let d = Declaration::parse("evm", "eip155:31337", None).unwrap();
        check(d, &[[2, 3]]);
    }

    #[test]
    fn a_swapped_nonce_is_refused() {
        let (public, nodes) = nodes();
        let d = Declaration::parse("bitcoin", "bitcoin-regtest", None).unwrap();
        let body = sample(&public, &d, "tier/hot", Uuid::new_v4()).encode();
        let id = Uuid::new_v4();
        let (mut a, from_a) = start(&nodes[0], id, &[1, 2], "vn", "BASE", &body).unwrap();
        let (mut b, from_b) = start(&nodes[1], id, &[1, 2], "vn", "BASE", &body).unwrap();
        a.next(&from_b).unwrap();
        let mut reveal = b.next(&from_a).unwrap();
        reveal[..33].copy_from_slice(&public);
        assert!(a.next(&reveal).is_none());
    }
}
