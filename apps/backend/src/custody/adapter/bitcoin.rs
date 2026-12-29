//! Bitcoin addresses and transactions. Custody outputs are BIP86 key-path P2TR, signed with
//! BIP340. Destinations may be any standard address of the declared network.

use std::collections::HashSet;

use bech32::{segwit, Hrp};
use k256::ProjectivePoint;
use sha2::{Digest, Sha256};

use super::envelope::{Envelope, Funding};
use super::keys::{self, Tweak};

/// Smallest output every standard type relays.
pub const DUST: u64 = 546;
pub const MAX_INPUTS: usize = 50;
const MAX_MONEY: u64 = 21_000_000 * 100_000_000;
const VERSION: u32 = 2;
const SEQUENCE: u32 = 0xffff_fffd;

pub struct Network {
    pub hrp: &'static str,
    /// `chain` in `getblockchaininfo`.
    pub core_chain: &'static str,
    p2pkh: u8,
    p2sh: u8,
}

pub fn network(network_id: &str) -> Option<Network> {
    let (hrp, core_chain, p2pkh, p2sh) = match network_id {
        "bitcoin-mainnet" => ("bc", "main", 0x00, 0x05),
        "bitcoin-testnet" => ("tb", "test", 0x6f, 0xc4),
        "bitcoin-testnet4" => ("tb", "testnet4", 0x6f, 0xc4),
        "bitcoin-signet" => ("tb", "signet", 0x6f, 0xc4),
        "bitcoin-regtest" => ("bcrt", "regtest", 0x6f, 0xc4),
        _ => return None,
    };
    Some(Network {
        hrp,
        core_chain,
        p2pkh,
        p2sh,
    })
}

/// BIP86: output key = even(internal) + H_TapTweak(internal) * G. The result is kept even.
pub fn taproot_tweak(master: &ProjectivePoint, child: Tweak) -> Tweak {
    let internal = child.even(master);
    let hash = keys::tagged_hash("TapTweak", &[&keys::x_only(&internal.apply(master))]);
    internal.then_add(keys::reduce(&hash)).even(master)
}

pub fn address(network_id: &str, program: &[u8; 32]) -> Option<String> {
    let hrp = Hrp::parse(network(network_id)?.hrp).ok()?;
    segwit::encode_v1(hrp, program).ok()
}

pub fn verify(program: &[u8; 32], digest: &[u8; 32], signature: &[u8]) -> bool {
    let (Ok(key), Ok(signature)) = (
        k256::schnorr::VerifyingKey::from_bytes(program),
        k256::schnorr::Signature::try_from(signature),
    ) else {
        return false;
    };
    key.verify_raw(digest, &signature).is_ok()
}

fn sha256d(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(Sha256::digest(bytes)).into()
}

fn base58check(text: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    if text.len() > 64 {
        return None;
    }
    let mut number: Vec<u8> = Vec::new(); // little endian
    for ch in text.bytes() {
        let mut carry = ALPHABET.iter().position(|a| *a == ch)? as u32;
        for byte in number.iter_mut() {
            carry += u32::from(*byte) * 58;
            *byte = carry as u8;
            carry >>= 8;
        }
        while carry > 0 {
            number.push(carry as u8);
            carry >>= 8;
        }
    }
    let zeros = text.bytes().take_while(|b| *b == b'1').count();
    let mut out = vec![0u8; zeros];
    out.extend(number.iter().rev());
    if out.len() < 5 {
        return None;
    }
    let check = out.split_off(out.len() - 4);
    (sha256d(&out)[..4] == check[..]).then_some(out)
}

fn p2tr(program: &[u8]) -> Vec<u8> {
    let mut script = vec![0x51, 0x20];
    script.extend_from_slice(program);
    script
}

/// Output script of an address on the declared network.
pub fn script_of(network_id: &str, address: &str) -> Option<Vec<u8>> {
    let net = network(network_id)?;
    if let Ok((hrp, version, program)) = segwit::decode(address) {
        if hrp.to_lowercase() != net.hrp {
            return None;
        }
        return match (version.to_u8(), program.len()) {
            (0, 20 | 32) => {
                let mut script = vec![0x00, program.len() as u8];
                script.extend_from_slice(&program);
                Some(script)
            }
            (1, 32) => Some(p2tr(&program)),
            _ => None,
        };
    }
    let payload = base58check(address)?;
    if payload.len() != 21 {
        return None;
    }
    let hash = &payload[1..];
    if payload[0] == net.p2pkh {
        Some([&[0x76, 0xa9, 0x14][..], hash, &[0x88, 0xac]].concat())
    } else if payload[0] == net.p2sh {
        Some([&[0xa9, 0x14][..], hash, &[0x87]].concat())
    } else {
        None
    }
}

/// Approximate virtual size of a key-path spend with two outputs.
pub fn vsize(inputs: usize) -> u64 {
    11 + 58 * inputs as u64 + 43 * 2
}

pub struct Tx {
    inputs: Vec<([u8; 36], u64, Vec<u8>)>,
    outputs: Vec<(u64, Vec<u8>)>,
}

fn compact(out: &mut Vec<u8>, n: usize) {
    if n < 0xfd {
        out.push(n as u8);
    } else {
        out.push(0xfd);
        out.extend_from_slice(&(n as u16).to_le_bytes());
    }
}

fn push_script(out: &mut Vec<u8>, script: &[u8]) {
    compact(out, script.len());
    out.extend_from_slice(script);
}

impl Tx {
    /// Output 0 pays `to`; output 1 returns change to `from`. `programs` are the output keys of
    /// the inputs, in order.
    pub fn build(envelope: &Envelope, programs: &[[u8; 32]]) -> Option<Self> {
        let Funding::Bitcoin { inputs } = &envelope.funding else {
            return None;
        };
        let amount = u64::try_from(envelope.amount).ok()?;
        let fee = u64::try_from(envelope.fee).ok()?;
        if inputs.is_empty()
            || inputs.len() > MAX_INPUTS
            || inputs.len() != programs.len()
            || !(DUST..=MAX_MONEY).contains(&amount)
            || fee == 0
            || fee > MAX_MONEY
        {
            return None;
        }
        let mut seen = HashSet::new();
        let mut total = 0u64;
        let mut built = Vec::with_capacity(inputs.len());
        for (input, program) in inputs.iter().zip(programs) {
            if input.value == 0
                || input.value > MAX_MONEY
                || !seen.insert((&input.txid, input.vout))
            {
                return None;
            }
            let mut txid = hex::decode(&input.txid).ok()?;
            if txid.len() != 32 {
                return None;
            }
            txid.reverse();
            let mut outpoint = [0u8; 36];
            outpoint[..32].copy_from_slice(&txid);
            outpoint[32..].copy_from_slice(&input.vout.to_le_bytes());
            total = total.checked_add(input.value)?;
            built.push((outpoint, input.value, p2tr(program)));
        }
        let change = total.checked_sub(amount + fee)?;
        let mut outputs = vec![(amount, script_of(&envelope.network_id, &envelope.to)?)];
        if change > 0 {
            if change < DUST {
                return None;
            }
            outputs.push((change, script_of(&envelope.network_id, &envelope.from)?));
        }
        Some(Self {
            inputs: built,
            outputs,
        })
    }

    fn body(&self, out: &mut Vec<u8>) {
        compact(out, self.inputs.len());
        for (outpoint, _, _) in &self.inputs {
            out.extend_from_slice(outpoint);
            out.push(0);
            out.extend_from_slice(&SEQUENCE.to_le_bytes());
        }
        compact(out, self.outputs.len());
        out.extend(self.output_bytes());
    }

    fn output_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (value, script) in &self.outputs {
            out.extend_from_slice(&value.to_le_bytes());
            push_script(&mut out, script);
        }
        out
    }

    pub fn txid(&self) -> String {
        let mut raw = VERSION.to_le_bytes().to_vec();
        self.body(&mut raw);
        raw.extend_from_slice(&0u32.to_le_bytes());
        let mut hash = sha256d(&raw);
        hash.reverse();
        hex::encode(hash)
    }

    /// BIP341 signature message for a key-path spend, SIGHASH_DEFAULT, no annex.
    pub fn sighash(&self, index: usize) -> [u8; 32] {
        let (mut prevouts, mut amounts, mut scripts, mut sequences) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (outpoint, value, script) in &self.inputs {
            prevouts.extend_from_slice(outpoint);
            amounts.extend_from_slice(&value.to_le_bytes());
            push_script(&mut scripts, script);
            sequences.extend_from_slice(&SEQUENCE.to_le_bytes());
        }
        let mut msg = vec![0x00, 0x00];
        msg.extend_from_slice(&VERSION.to_le_bytes());
        msg.extend_from_slice(&0u32.to_le_bytes());
        for part in [
            &prevouts,
            &amounts,
            &scripts,
            &sequences,
            &self.output_bytes(),
        ] {
            msg.extend_from_slice(&Sha256::digest(part));
        }
        msg.push(0x00);
        msg.extend_from_slice(&(index as u32).to_le_bytes());
        keys::tagged_hash("TapSighash", &[&msg])
    }

    pub fn signed(&self, signatures: &[u8]) -> Option<Vec<u8>> {
        if signatures.len() != 64 * self.inputs.len() {
            return None;
        }
        let mut raw = VERSION.to_le_bytes().to_vec();
        raw.extend_from_slice(&[0x00, 0x01]);
        self.body(&mut raw);
        for signature in signatures.chunks(64) {
            raw.extend_from_slice(&[0x01, 0x40]);
            raw.extend_from_slice(signature);
        }
        raw.extend_from_slice(&0u32.to_le_bytes());
        Some(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bip86_vector() {
        // BIP86 test vector, m/86'/0'/0'/0/0.
        let internal =
            hex::decode("cc8a4bc64d897bddc5fbc2f670f7a8ba0b386779106cf1223c6fc5d7cd6fc115")
                .unwrap();
        let master = keys::decode_point(&[&[0x02][..], &internal].concat()).unwrap();
        let tweak = taproot_tweak(
            &master,
            Tweak {
                negate: false,
                offset: k256::Scalar::ZERO,
            },
        );
        let program = keys::x_only(&tweak.apply(&master));
        assert_eq!(
            address("bitcoin-mainnet", &program).unwrap(),
            "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr"
        );
    }

    #[test]
    fn destinations_follow_the_declared_network() {
        let legacy = "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2";
        assert_eq!(script_of("bitcoin-mainnet", legacy).unwrap()[0], 0x76);
        assert!(script_of("bitcoin-regtest", legacy).is_none());
        let segwit = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
        assert_eq!(script_of("bitcoin-mainnet", segwit).unwrap().len(), 22);
        assert!(script_of("bitcoin-signet", segwit).is_none());
        assert!(script_of(
            "bitcoin-mainnet",
            "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5"
        )
        .is_none());
        assert!(network("bitcoin-moon").is_none());
    }
}
