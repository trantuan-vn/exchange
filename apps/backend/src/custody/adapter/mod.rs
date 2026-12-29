//! Chain adapters chosen by the declaration on each token's policy. Nothing here looks at a
//! ticker. A new family is one more [`Family`] value and one more [`ChainAdapter`].

pub mod bitcoin;
mod bitcoin_node;
pub mod envelope;
pub mod evm;
mod evm_node;
pub mod funding;
pub mod keys;
pub mod rpc;
mod scan;

use k256::ProjectivePoint;
use sqlx::{Executor, Postgres};
use uuid::Uuid;

use self::envelope::{Envelope, Funding};
use self::keys::{KeyPath, Tweak};
use crate::custody::chain::{self, ChainBroadcast, ChainSource};
use crate::custody::policy::{self, AssetPolicy};
use crate::db::Db;
use crate::errors::{ExchangeError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Sim,
    Bitcoin,
    Evm,
    Other,
}

impl Family {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "sim" => Some(Self::Sim),
            "bitcoin" => Some(Self::Bitcoin),
            "evm" => Some(Self::Evm),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sim => "sim",
            Self::Bitcoin => "bitcoin",
            Self::Evm => "evm",
            Self::Other => "other",
        }
    }

    pub fn is_real(self) -> bool {
        matches!(self, Self::Bitcoin | Self::Evm)
    }
}

/// The chain a token lives on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub family: Family,
    pub network_id: String,
    pub contract: Option<String>,
}

fn invalid(message: &str) -> ExchangeError {
    ExchangeError::InvalidParameter {
        message: message.to_string(),
    }
}

impl Declaration {
    pub fn sim() -> Self {
        Self {
            family: Family::Sim,
            network_id: "sim".to_string(),
            contract: None,
        }
    }

    pub fn parse(network: &str, network_id: &str, contract: Option<&str>) -> Result<Self> {
        let family = Family::parse(network.trim()).ok_or_else(|| invalid("unknown network"))?;
        let mut network_id = network_id.trim().to_string();
        let mut contract = contract
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_string);
        match family {
            Family::Sim => {
                if network_id.is_empty() {
                    network_id = "sim".to_string();
                }
                if network_id != "sim" || contract.is_some() {
                    return Err(invalid("sim takes network_id sim and no contract"));
                }
            }
            Family::Bitcoin => {
                if bitcoin::network(&network_id).is_none() {
                    return Err(invalid(
                        "network_id must be bitcoin-mainnet, -testnet, -testnet4, -signet or -regtest",
                    ));
                }
                if contract.is_some() {
                    return Err(invalid("bitcoin takes no contract"));
                }
            }
            Family::Evm => {
                if evm::chain_id(&network_id).is_none() {
                    return Err(invalid("network_id must be eip155:<chain id>"));
                }
                if let Some(text) = &contract {
                    contract = Some(
                        evm::canonical(text)
                            .ok_or_else(|| invalid("contract is not an EVM address"))?,
                    );
                }
            }
            Family::Other => {
                if network_id.is_empty() {
                    return Err(invalid("network_id is required"));
                }
            }
        }
        Ok(Self {
            family,
            network_id,
            contract,
        })
    }

    pub fn of(policy: &AssetPolicy) -> Result<Self> {
        Self::parse(
            &policy.network,
            &policy.network_id,
            policy.contract.as_deref(),
        )
        .map_err(|_| ExchangeError::CustodyIncomplete)
    }

    pub fn adapter(&self) -> Result<&'static dyn ChainAdapter> {
        match self.family {
            Family::Sim => Ok(&SimAdapter),
            Family::Bitcoin => Ok(&BitcoinAdapter),
            Family::Evm => Ok(&EvmAdapter),
            Family::Other => Err(ExchangeError::CustodyIncomplete),
        }
    }

    /// Whether two spellings of `address` that differ only in case are the same address.
    pub fn ignores_case(&self, address: &str) -> bool {
        match self.family {
            Family::Evm => true,
            Family::Bitcoin => bitcoin::network(&self.network_id).is_some_and(|net| {
                address
                    .to_ascii_lowercase()
                    .starts_with(&format!("{}1", net.hrp))
            }),
            _ => false,
        }
    }

    pub(crate) fn tweak(
        &self,
        master: &ProjectivePoint,
        venue: &str,
        token: &str,
        path: &KeyPath,
    ) -> Tweak {
        let child = keys::child_tweak(master, venue, token, path);
        match self.family {
            Family::Bitcoin => bitcoin::taproot_tweak(master, child),
            _ => child,
        }
    }

    pub(crate) fn address(&self, point: &ProjectivePoint) -> Option<String> {
        match self.family {
            Family::Bitcoin => bitcoin::address(&self.network_id, &keys::x_only(point)),
            Family::Evm => Some(evm::address(point)),
            _ => None,
        }
    }

    /// Cluster address at `path`.
    pub fn derive(
        &self,
        master: &ProjectivePoint,
        venue: &str,
        token: &str,
        path: &KeyPath,
    ) -> Option<String> {
        self.address(&self.tweak(master, venue, token, path).apply(master))
    }
}

/// What differs between chain families. Import and broadcast run in [`DeclaredChain`].
pub trait ChainAdapter: Sync {
    fn family(&self) -> Family;

    /// Canonical form of an address that obeys the family's rules on this network.
    fn validate_address(&self, declaration: &Declaration, address: &str) -> Option<String>;

    /// Address for one account. `master` is the cluster point; sim ignores it.
    fn issue_deposit_address(
        &self,
        declaration: &Declaration,
        master: Option<&ProjectivePoint>,
        venue: &str,
        token: &str,
        account: Uuid,
        index: i64,
    ) -> Option<String>;

    /// Whether an envelope's funding belongs to this family and can be encoded.
    fn check_unsigned_tx(&self, envelope: &Envelope) -> bool;
}

struct SimAdapter;
struct BitcoinAdapter;
struct EvmAdapter;

fn issue_real(
    declaration: &Declaration,
    master: Option<&ProjectivePoint>,
    venue: &str,
    token: &str,
    account: Uuid,
    index: i64,
) -> Option<String> {
    let path = KeyPath::Deposit {
        account,
        index: u32::try_from(index).ok()?,
    };
    declaration.derive(master?, venue, token, &path)
}

impl ChainAdapter for SimAdapter {
    fn family(&self) -> Family {
        Family::Sim
    }
    fn validate_address(&self, _: &Declaration, address: &str) -> Option<String> {
        Some(address.to_string())
    }
    fn issue_deposit_address(
        &self,
        _: &Declaration,
        _: Option<&ProjectivePoint>,
        venue: &str,
        token: &str,
        account: Uuid,
        index: i64,
    ) -> Option<String> {
        Some(crate::custody::addresses::sim_address(
            venue, account, token, index,
        ))
    }
    fn check_unsigned_tx(&self, _: &Envelope) -> bool {
        false
    }
}

impl ChainAdapter for BitcoinAdapter {
    fn family(&self) -> Family {
        Family::Bitcoin
    }
    fn validate_address(&self, declaration: &Declaration, address: &str) -> Option<String> {
        bitcoin::script_of(&declaration.network_id, address)?;
        // Bech32 is case-insensitive; base58 is not.
        let lower = address.to_ascii_lowercase();
        let hrp = bitcoin::network(&declaration.network_id)?.hrp;
        Some(if lower.starts_with(&format!("{hrp}1")) {
            lower
        } else {
            address.to_string()
        })
    }
    fn issue_deposit_address(
        &self,
        d: &Declaration,
        master: Option<&ProjectivePoint>,
        venue: &str,
        token: &str,
        account: Uuid,
        index: i64,
    ) -> Option<String> {
        issue_real(d, master, venue, token, account, index)
    }
    fn check_unsigned_tx(&self, envelope: &Envelope) -> bool {
        match &envelope.funding {
            Funding::Bitcoin { inputs } => {
                bitcoin::Tx::build(envelope, &vec![[0; 32]; inputs.len()]).is_some()
            }
            _ => false,
        }
    }
}

impl ChainAdapter for EvmAdapter {
    fn family(&self) -> Family {
        Family::Evm
    }
    fn validate_address(&self, _: &Declaration, address: &str) -> Option<String> {
        evm::canonical(address).filter(|a| a != "0x0000000000000000000000000000000000000000")
    }
    fn issue_deposit_address(
        &self,
        d: &Declaration,
        master: Option<&ProjectivePoint>,
        venue: &str,
        token: &str,
        account: Uuid,
        index: i64,
    ) -> Option<String> {
        issue_real(d, master, venue, token, account, index)
    }
    fn check_unsigned_tx(&self, envelope: &Envelope) -> bool {
        evm::Tx::build(envelope).is_some()
    }
}

/// The declared pattern, evaluated by the same engine the withdrawal gate uses.
pub async fn matches_pattern<'e, E>(executor: E, pattern: &str, address: &str) -> Result<bool>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar("SELECT $1 ~ $2")
        .bind(address)
        .bind(pattern)
        .fetch_one(executor)
        .await
        .map_err(|_| invalid("address_pattern is not a valid regular expression"))
}

/// Pattern and family rules. Returns the canonical address.
pub async fn validate_address(db: &Db, policy: &AssetPolicy, address: &str) -> Result<String> {
    let declaration = Declaration::of(policy)?;
    let adapter = declaration.adapter()?;
    if !matches_pattern(&db.postgres, &policy.address_pattern, address)
        .await
        .unwrap_or(false)
    {
        return Err(ExchangeError::AddressInvalid);
    }
    adapter
        .validate_address(&declaration, address)
        .ok_or(ExchangeError::AddressInvalid)
}

/// Whether `address` of `token` is matched without regard to case.
pub async fn ignores_case(db: &Db, token: &str, address: &str) -> Result<bool> {
    Ok(
        policy::effective_policy(&db.postgres, crate::venue::id(), token)
            .await?
            .and_then(|policy| Declaration::of(&policy).ok())
            .is_some_and(|declaration| declaration.ignores_case(address)),
    )
}

/// Refuse a declaration whose pattern would reject the addresses the adapter issues.
pub async fn check_declaration(db: &Db, declaration: &Declaration, pattern: &str) -> Result<()> {
    if !declaration.family.is_real() {
        return Ok(());
    }
    let sample = declaration
        .derive(
            &ProjectivePoint::GENERATOR,
            "sample",
            "SAMPLE",
            &KeyPath::Tier("hot"),
        )
        .ok_or(ExchangeError::CustodyIncomplete)?;
    if !matches_pattern(&db.postgres, pattern, &sample).await? {
        return Err(invalid("address_pattern rejects addresses of this network"));
    }
    Ok(())
}

/// Declaration for a new policy row. Without `network` the token keeps its latest declaration,
/// or `sim` for its first row.
pub async fn declare(
    db: &Db,
    token: &str,
    network: Option<&str>,
    network_id: Option<&str>,
    contract: Option<&str>,
    pattern: &str,
) -> Result<Declaration> {
    let given = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    let (network, network_id, contract) = (given(network), given(network_id), given(contract));
    let declaration = match network {
        Some(network) => Declaration::parse(
            &network,
            network_id.as_deref().unwrap_or(""),
            contract.as_deref(),
        )?,
        None if network_id.is_some() || contract.is_some() => {
            return Err(invalid("network is required with network_id or contract"));
        }
        None => {
            let latest: Option<(String, String, Option<String>)> = sqlx::query_as(
                "SELECT network::TEXT, network_id, contract FROM asset_policies
                 WHERE venue_id = $1 AND token_ticker = $2 ORDER BY effective_at DESC LIMIT 1",
            )
            .bind(crate::venue::id())
            .bind(token)
            .fetch_optional(&db.postgres)
            .await?;
            match latest {
                Some((network, id, contract)) => {
                    Declaration::parse(&network, &id, contract.as_deref())?
                }
                None => Declaration::sim(),
            }
        }
    };
    check_declaration(db, &declaration, pattern).await?;
    Ok(declaration)
}

/// The cluster address for an operating tier.
pub async fn cluster_address(
    db: &Db,
    policy: &AssetPolicy,
    tier: &str,
) -> Result<(String, KeyPath)> {
    let declaration = Declaration::of(policy)?;
    let path = KeyPath::tier(tier).ok_or_else(|| invalid("unknown tier"))?;
    let master = keys::require(&db.postgres).await?;
    let address = declaration
        .derive(&master, &policy.venue_id, &policy.token_ticker, &path)
        .ok_or(ExchangeError::CustodyIncomplete)?;
    Ok((address, path))
}

/// `(address to store, key path)` for an operating address staff pasted.
pub async fn accept_operating_address(
    db: &Db,
    token: &str,
    tier: &str,
    address: &str,
) -> Result<(String, Option<String>)> {
    let Some(policy) = policy::effective_policy(&db.postgres, crate::venue::id(), token).await?
    else {
        return Ok((address.to_string(), None));
    };
    if policy.network == "sim" || policy.network == "other" {
        return Ok((address.to_string(), None));
    }
    let canonical = validate_address(db, &policy, address).await?;
    let (expected, path) = cluster_address(db, &policy, tier).await?;
    if canonical != expected {
        return Err(ExchangeError::AddressInvalid);
    }
    Ok((canonical, Some(path.to_string())))
}

/// Import and broadcast for one token, on the chain its policy declares.
pub struct DeclaredChain {
    policy: AssetPolicy,
    declaration: Declaration,
}

impl DeclaredChain {
    pub fn for_policy(policy: &AssetPolicy) -> Result<Self> {
        let declaration = Declaration::of(policy)?;
        declaration.adapter()?;
        Ok(Self {
            policy: policy.clone(),
            declaration,
        })
    }

    pub fn family(&self) -> Family {
        self.declaration.family
    }

    async fn known(&self, rpc: &rpc::Rpc, hash: &str) -> Result<bool> {
        match self.declaration.family {
            Family::Bitcoin => bitcoin_node::known(rpc, hash).await,
            _ => evm_node::known(rpc, hash).await,
        }
    }

    /// Send to every source. One acceptance is enough.
    async fn send(&self, db: &Db, token: &str, tx: &scan::SignedTx) -> Result<()> {
        let mut last = ExchangeError::CustodyIncomplete;
        let mut sent = false;
        for source in scan::sources(db, token).await? {
            let result = match self.declaration.family {
                Family::Bitcoin => bitcoin_node::send(&source.rpc, tx).await,
                _ => evm_node::send(&source.rpc, tx).await,
            };
            match result {
                Ok(()) => sent = true,
                Err(error) => {
                    if self.known(&source.rpc, &tx.tx_hash).await.unwrap_or(false) {
                        sent = true;
                    } else {
                        last = error;
                    }
                }
            }
        }
        if sent {
            Ok(())
        } else {
            Err(last)
        }
    }
}

/// Sim tokens keep the behaviour `custodyd` had before adapters.
macro_rules! on_sim {
    ($chain:ident => $call:expr) => {{
        #[cfg(feature = "test-tools")]
        let $chain = crate::custody::sim::SimChain;
        #[cfg(not(feature = "test-tools"))]
        let $chain = chain::Unconfigured;
        $call
    }};
}

impl ChainSource for DeclaredChain {
    async fn import(&self, db: &Db, token: &str) -> Result<()> {
        if self.family() == Family::Sim {
            return on_sim!(sim => sim.import(db, token).await);
        }
        scan::import(db, &self.policy, &self.declaration).await
    }
}

impl ChainBroadcast for DeclaredChain {
    fn hash_of(&self, body: &[u8]) -> String {
        chain::Unconfigured.hash_of(body)
    }

    async fn signed_hash(&self, db: &Db, token: &str, id: Uuid, body: &[u8]) -> Result<String> {
        if self.family() == Family::Sim {
            return Ok(self.hash_of(body));
        }
        sqlx::query_scalar(
            "SELECT tx_hash FROM chain_signed_txs WHERE id = $1 AND token_ticker = $2 AND body = $3",
        )
        .bind(id)
        .bind(token)
        .bind(body)
        .fetch_optional(&db.postgres)
        .await?
        .ok_or_else(|| ExchangeError::Internal(format!("{id} has no signed chain transaction")))
    }

    fn isolates_failures(&self) -> bool {
        self.family().is_real()
    }

    async fn seen(&self, db: &Db, token: &str, tx_hash: &str) -> Result<bool> {
        if self.family() == Family::Sim {
            return on_sim!(sim => sim.seen(db, token, tx_hash).await);
        }
        let recorded: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM chain_spends sp JOIN chain_sources s ON s.id = sp.source_id
             WHERE s.venue_id = $1 AND sp.token_ticker = $2 AND sp.tx_hash = $3)",
        )
        .bind(crate::venue::id())
        .bind(token)
        .bind(tx_hash)
        .fetch_one(&db.postgres)
        .await?;
        if recorded {
            return Ok(true);
        }
        for source in scan::sources(db, token).await? {
            if self.known(&source.rpc, tx_hash).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// A signed transaction stays alive until another one has provably taken its funds. While it
    /// is alive and missing from the network it is sent again.
    async fn pending(&self, db: &Db, token: &str, tx_hash: &str) -> Result<bool> {
        if self.family() == Family::Sim {
            return on_sim!(sim => sim.pending(db, token, tx_hash).await);
        }
        let Some(tx) = scan::signed_by_hash(db, token, tx_hash).await? else {
            return Ok(true);
        };
        let sources = scan::sources(db, token).await?;
        for source in &sources {
            if self.known(&source.rpc, tx_hash).await? {
                return Ok(true);
            }
        }
        let depth = self.policy.confirmations_final;
        let mut dead = 0;
        for source in &sources {
            let conflicted = match self.declaration.family {
                Family::Bitcoin => bitcoin_node::conflicted(db, source.id, &tx, depth).await?,
                _ => evm_node::conflicted(&source.rpc, &tx, depth).await?,
            };
            dead += usize::from(conflicted);
        }
        if dead >= self.policy.min_sources.max(1) {
            return Ok(false);
        }
        if let Err(error) = self.send(db, token, &tx).await {
            log::warn!("{token}: resending {tx_hash} failed: {error}");
        }
        Ok(true)
    }

    async fn broadcast(&self, db: &Db, token: &str, body: &[u8]) -> Result<String> {
        if self.family() == Family::Sim {
            return on_sim!(sim => sim.broadcast(db, token, body).await);
        }
        let envelope = Envelope::decode(body)
            .ok_or_else(|| ExchangeError::Internal("not a chain body".to_string()))?;
        let hash = self.signed_hash(db, token, envelope.id, body).await?;
        let tx = scan::signed_by_hash(db, token, &hash)
            .await?
            .ok_or(ExchangeError::CustodyIncomplete)?;
        self.send(db, token, &tx).await?;
        Ok(hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_family_has_its_own_adapter() {
        let master = ProjectivePoint::GENERATOR * k256::Scalar::from(7u64);
        let account = Uuid::new_v4();
        let btc = Declaration::parse("bitcoin", "bitcoin-regtest", None).unwrap();
        let eth = Declaration::parse("evm", "eip155:31337", None).unwrap();
        let issue = |d: &Declaration, token: &str| {
            d.adapter()
                .unwrap()
                .issue_deposit_address(d, Some(&master), "vn", token, account, 0)
                .unwrap()
        };
        let a = issue(&btc, "AAA");
        let b = issue(&eth, "AAA");
        assert!(a.starts_with("bcrt1p"));
        assert!(b.starts_with("0x") && b.len() == 42);
        assert_eq!(a, issue(&btc, "AAA"));
        assert_ne!(a, issue(&btc, "BBB"));
        assert!(btc.adapter().unwrap().validate_address(&btc, &b).is_none());
        assert!(eth.adapter().unwrap().validate_address(&eth, &a).is_none());
        assert!(issue(&Declaration::sim(), "AAA").starts_with("sim1"));
        let other = Declaration::parse("other", "solana-devnet", None).unwrap();
        assert!(matches!(
            other.adapter(),
            Err(ExchangeError::CustodyIncomplete)
        ));
    }
}
