//! EVM addresses and EIP-155 transactions, signed with recoverable ECDSA.

use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
use k256::ProjectivePoint;
use sha3::{Digest, Keccak256};

use super::envelope::{Envelope, Funding};
use super::keys;

pub const NATIVE_GAS: u64 = 21_000;
pub const TOKEN_GAS: u64 = 100_000;
pub const TRANSFER_TOPIC: &str =
    "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef";

pub fn keccak(bytes: &[u8]) -> [u8; 32] {
    Keccak256::digest(bytes).into()
}

pub fn chain_id(network_id: &str) -> Option<u64> {
    let digits = network_id.strip_prefix("eip155:")?;
    if digits.is_empty()
        || digits.len() > 15
        || digits.starts_with('0')
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    digits.parse().ok()
}

pub fn address(point: &ProjectivePoint) -> String {
    format!(
        "0x{}",
        hex::encode(&keccak(&keys::uncompressed_xy(point))[12..])
    )
}

/// Bytes of an address. Mixed case must carry a valid EIP-55 checksum.
pub fn parse_address(text: &str) -> Option<[u8; 20]> {
    let body = text.strip_prefix("0x")?;
    if body.len() != 40 {
        return None;
    }
    let bytes: [u8; 20] = hex::decode(body).ok()?.try_into().ok()?;
    let lower = body.to_ascii_lowercase();
    if body != lower && body != body.to_ascii_uppercase() {
        let hash = keccak(lower.as_bytes());
        for (i, ch) in body.bytes().enumerate() {
            let nibble = (hash[i / 2] >> (if i % 2 == 0 { 4 } else { 0 })) & 0xf;
            if ch.is_ascii_alphabetic() && ch.is_ascii_uppercase() != (nibble >= 8) {
                return None;
            }
        }
    }
    Some(bytes)
}

pub fn canonical(text: &str) -> Option<String> {
    parse_address(text).map(|bytes| format!("0x{}", hex::encode(bytes)))
}

pub fn verify(public: &ProjectivePoint, digest: &[u8; 32], signature: &[u8]) -> bool {
    if signature.len() != 65 || signature[64] > 1 {
        return false;
    }
    let (Ok(sig), Some(id)) = (
        Signature::from_slice(&signature[..64]),
        RecoveryId::from_byte(signature[64]),
    ) else {
        return false;
    };
    if sig.normalize_s().is_some() {
        return false;
    }
    VerifyingKey::recover_from_prehash(digest, &sig, id)
        .is_ok_and(|key| ProjectivePoint::from(*key.as_affine()) == *public)
}

pub fn gas_limit(contract: bool) -> u64 {
    if contract {
        TOKEN_GAS
    } else {
        NATIVE_GAS
    }
}

pub fn word(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[32 - bytes.len()..].copy_from_slice(bytes);
    out
}

pub struct Tx {
    pub nonce: u64,
    pub gas_price: u128,
    pub gas_limit: u64,
    pub to: [u8; 20],
    pub value: u128,
    pub data: Vec<u8>,
    pub chain_id: u64,
}

fn rlp_len(out: &mut Vec<u8>, base: u8, len: usize) {
    if len < 56 {
        out.push(base + len as u8);
    } else {
        let bytes = trimmed(&(len as u64).to_be_bytes()).to_vec();
        out.push(base + 55 + bytes.len() as u8);
        out.extend(bytes);
    }
}

fn rlp_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.len() == 1 && bytes[0] < 0x80 {
        out.push(bytes[0]);
    } else {
        rlp_len(out, 0x80, bytes.len());
        out.extend_from_slice(bytes);
    }
}

fn rlp_list(payload: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 4);
    rlp_len(&mut out, 0xc0, payload.len());
    out.extend(payload);
    out
}

fn trimmed(bytes: &[u8]) -> &[u8] {
    let start = bytes.iter().position(|b| *b != 0).unwrap_or(bytes.len());
    &bytes[start..]
}

fn rlp_uint(out: &mut Vec<u8>, value: u128) {
    rlp_bytes(out, trimmed(&value.to_be_bytes()));
}

impl Tx {
    /// `fee` is the most the transaction may pay, in wei.
    pub fn build(envelope: &Envelope) -> Option<Self> {
        let Funding::Evm { nonce } = envelope.funding else {
            return None;
        };
        let to = parse_address(&envelope.to)?;
        let gas_limit = gas_limit(envelope.contract.is_some());
        let gas_price = envelope.fee / u128::from(gas_limit);
        if gas_price == 0 || envelope.amount == 0 || to == [0; 20] {
            return None;
        }
        let (to, value, data) = match &envelope.contract {
            None => (to, envelope.amount, Vec::new()),
            Some(contract) => {
                let mut data = vec![0xa9, 0x05, 0x9c, 0xbb];
                data.extend_from_slice(&word(&to));
                data.extend_from_slice(&word(&envelope.amount.to_be_bytes()));
                (parse_address(contract)?, 0, data)
            }
        };
        Some(Self {
            nonce,
            gas_price,
            gas_limit,
            to,
            value,
            data,
            chain_id: chain_id(&envelope.network_id)?,
        })
    }

    fn fields(&self) -> Vec<u8> {
        let mut out = Vec::new();
        rlp_uint(&mut out, self.nonce.into());
        rlp_uint(&mut out, self.gas_price);
        rlp_uint(&mut out, self.gas_limit.into());
        rlp_bytes(&mut out, &self.to);
        rlp_uint(&mut out, self.value);
        rlp_bytes(&mut out, &self.data);
        out
    }

    pub fn sighash(&self) -> [u8; 32] {
        let mut out = self.fields();
        rlp_uint(&mut out, self.chain_id.into());
        out.extend_from_slice(&[0x80, 0x80]);
        keccak(&rlp_list(out))
    }

    pub fn signed(&self, signature: &[u8]) -> Option<Vec<u8>> {
        if signature.len() != 65 || signature[64] > 1 {
            return None;
        }
        let mut out = self.fields();
        rlp_uint(
            &mut out,
            u128::from(self.chain_id) * 2 + 35 + u128::from(signature[64]),
        );
        rlp_bytes(&mut out, trimmed(&signature[..32]));
        rlp_bytes(&mut out, trimmed(&signature[32..64]));
        Some(rlp_list(out))
    }
}

pub fn tx_hash(raw: &[u8]) -> String {
    format!("0x{}", hex::encode(keccak(raw)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::ecdsa::SigningKey;

    #[test]
    fn eip155_vector() {
        let key = SigningKey::from_slice(&[0x46; 32]).unwrap();
        let public = ProjectivePoint::from(*key.verifying_key().as_affine());
        assert_eq!(
            address(&public),
            "0x9d8a62f656a8d1615c1294fd71e9cfb3e4855a4f"
        );
        let tx = Tx {
            nonce: 9,
            gas_price: 20_000_000_000,
            gas_limit: 21_000,
            to: [0x35; 20],
            value: 1_000_000_000_000_000_000,
            data: Vec::new(),
            chain_id: 1,
        };
        let (sig, id) = key.sign_prehash_recoverable(&tx.sighash()).unwrap();
        let mut signature = sig.to_bytes().to_vec();
        signature.push(id.to_byte());
        assert!(verify(&public, &tx.sighash(), &signature));
        assert_eq!(
            hex::encode(tx.signed(&signature).unwrap()),
            "f86c098504a817c800825208943535353535353535353535353535353535353535880de0b6b3a76400008025a028ef61340bd939bc2195fe537567866003e1a15d3c71ff63e1590620aa636276a067cbe9d8997f761aecb703304b3800ccf555c9f3dc64214b297fb1966a3b6d83"
        );
    }

    #[test]
    fn checksum_and_chain_id() {
        assert!(parse_address("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed").is_some());
        assert!(parse_address("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD").is_none());
        assert_eq!(chain_id("eip155:31337"), Some(31337));
        assert_eq!(chain_id("eip155:0"), None);
        assert_eq!(chain_id("31337"), None);
    }
}
