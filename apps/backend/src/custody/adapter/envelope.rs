//! Unsigned body of a real-chain transaction. The signer builds it; the MPC coordinator rebuilds
//! it from the approved fields and its own declaration of the token and compares the bytes.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::keys::{self, KeyPath, Tweak};
use super::{bitcoin, evm, Declaration, Family};
use k256::ProjectivePoint;

const PREFIX: &[u8] = b"chain1:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub network: String,
    pub network_id: String,
    pub contract: Option<String>,
    pub id: Uuid,
    pub from: String,
    pub from_path: String,
    pub to: String,
    /// Path of the destination when it is another cluster address.
    pub to_path: Option<String>,
    #[serde(with = "decimal")]
    pub amount: u128,
    #[serde(with = "decimal")]
    pub fee: u128,
    pub funding: Funding,
}

/// The chain-specific part the signer chooses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Funding {
    Bitcoin { inputs: Vec<Input> },
    Evm { nonce: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub txid: String,
    pub vout: u32,
    pub value: u64,
    pub path: String,
}

mod decimal {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &u128, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&value.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    /// BIP340 Schnorr, 64 bytes.
    Bip340,
    /// Recoverable ECDSA, r || s || v, 65 bytes.
    Ecdsa,
}

/// One signature the cluster has to produce.
#[derive(Debug, Clone)]
pub struct SignJob {
    pub scheme: Scheme,
    pub digest: [u8; 32],
    pub tweak: Tweak,
    pub public: ProjectivePoint,
}

impl Envelope {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = PREFIX.to_vec();
        out.extend(serde_json::to_vec(self).expect("envelope serializes"));
        out
    }

    /// Only the canonical encoding is accepted.
    pub fn decode(body: &[u8]) -> Option<Self> {
        let envelope: Self = serde_json::from_slice(body.strip_prefix(PREFIX)?).ok()?;
        (envelope.encode() == body).then_some(envelope)
    }

    pub fn is_envelope(body: &[u8]) -> bool {
        body.starts_with(PREFIX)
    }

    pub fn declaration(&self) -> Option<Declaration> {
        Declaration::parse(&self.network, &self.network_id, self.contract.as_deref()).ok()
    }

    /// Every path this transaction spends from.
    pub fn source_paths(&self) -> Option<Vec<KeyPath>> {
        let mut paths = vec![KeyPath::parse(&self.from_path)?];
        if let Funding::Bitcoin { inputs } = &self.funding {
            for input in inputs {
                paths.push(KeyPath::parse(&input.path)?);
            }
        }
        Some(paths)
    }

    /// Signatures needed, after checking that every address matches its path.
    pub fn jobs(&self, master: &[u8], venue: &str, token: &str) -> Option<Vec<SignJob>> {
        let master = keys::decode_point(master)?;
        let declaration = self.declaration()?;
        let tweak_of = |path: &str| -> Option<Tweak> {
            Some(declaration.tweak(&master, venue, token, &KeyPath::parse(path)?))
        };
        let from_tweak = tweak_of(&self.from_path)?;
        let from_point = from_tweak.apply(&master);
        if declaration.address(&from_point)? != self.from {
            return None;
        }
        if let Some(path) = &self.to_path {
            if declaration.address(&tweak_of(path)?.apply(&master))? != self.to {
                return None;
            }
        }
        match (declaration.family, &self.funding) {
            (Family::Bitcoin, Funding::Bitcoin { inputs }) => {
                let mut jobs = Vec::with_capacity(inputs.len());
                let mut programs = Vec::with_capacity(inputs.len());
                for input in inputs {
                    let tweak = tweak_of(&input.path)?;
                    let public = tweak.apply(&master);
                    programs.push(keys::x_only(&public));
                    jobs.push(SignJob {
                        scheme: Scheme::Bip340,
                        digest: [0; 32],
                        tweak,
                        public,
                    });
                }
                let tx = bitcoin::Tx::build(self, &programs)?;
                for (index, job) in jobs.iter_mut().enumerate() {
                    job.digest = tx.sighash(index);
                }
                Some(jobs)
            }
            (Family::Evm, Funding::Evm { .. }) => Some(vec![SignJob {
                scheme: Scheme::Ecdsa,
                digest: evm::Tx::build(self)?.sighash(),
                tweak: from_tweak,
                public: from_point,
            }]),
            _ => None,
        }
    }

    /// `(tx hash, raw bytes)` once every job is signed.
    pub fn assemble(&self, jobs: &[SignJob], signature: &[u8]) -> Option<(String, Vec<u8>)> {
        if !verify_jobs(jobs, signature) {
            return None;
        }
        match &self.funding {
            Funding::Bitcoin { .. } => {
                let programs: Vec<[u8; 32]> =
                    jobs.iter().map(|job| keys::x_only(&job.public)).collect();
                let tx = bitcoin::Tx::build(self, &programs)?;
                Some((tx.txid(), tx.signed(signature)?))
            }
            Funding::Evm { .. } => {
                let raw = evm::Tx::build(self)?.signed(signature)?;
                Some((evm::tx_hash(&raw), raw))
            }
        }
    }
}

impl Scheme {
    pub fn signature_len(self) -> usize {
        match self {
            Self::Bip340 => 64,
            Self::Ecdsa => 65,
        }
    }
}

pub fn verify_jobs(jobs: &[SignJob], signature: &[u8]) -> bool {
    let total: usize = jobs.iter().map(|job| job.scheme.signature_len()).sum();
    if jobs.is_empty() || signature.len() != total {
        return false;
    }
    let mut rest = signature;
    for job in jobs {
        let (part, tail) = rest.split_at(job.scheme.signature_len());
        rest = tail;
        if !verify_job(job, part) {
            return false;
        }
    }
    true
}

pub fn verify_job(job: &SignJob, signature: &[u8]) -> bool {
    match job.scheme {
        Scheme::Bip340 => bitcoin::verify(&keys::x_only(&job.public), &job.digest, signature),
        Scheme::Ecdsa => evm::verify(&job.public, &job.digest, signature),
    }
}
