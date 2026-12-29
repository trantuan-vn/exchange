//! Real-chain adapters against a Bitcoin Core regtest node and an anvil node in Docker.
//! Tickers are arbitrary on purpose: only the declaration on the policy picks the chain.
//! `cargo test -p backend --features test-tools,hot-signer,mpc-test --test phase_c_tests chains::`

use super::*;
use backend::custody::adapter::envelope::{Envelope, Funding};
use backend::custody::adapter::rpc::Rpc;
use backend::custody::adapter::{self, keys, Declaration, DeclaredChain, Family};
use backend::custody::mpc::{test_policy, LocalCluster};
use backend::custody::{signer, transfers};

const BTC_PATTERN: &str = "^bcrt1[0-9a-z]{20,80}$";
const EVM_PATTERN: &str = "^0x[0-9a-fA-F]{40}$";
const OUTSIDE: &str = "0x00000000000000000000000000000000000c0ffe";
const GWEI: u128 = 1_000_000_000;
const ETHER: u128 = 1_000_000_000 * GWEI;
/// `decimals() = 6`, `balanceOf`, `mint(address,uint256)`, `transfer(address,uint256)`.
const ERC20: &str = include_str!("erc20.hex");

struct Node {
    id: String,
    urls: [String; 2],
    rpc: Rpc,
}

impl Drop for Node {
    fn drop(&mut self) {
        let _ = std::process::Command::new("docker")
            .args(["rm", "-f", &self.id])
            .output();
    }
}

/// A second TCP port that copies everything to `host`.
fn relay(host: &str) -> u16 {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;
    let listener = TcpListener::bind("127.0.0.1:0").expect("relay");
    let port = listener.local_addr().expect("addr").port();
    let host = host.to_string();
    thread::spawn(move || {
        for incoming in listener.incoming().flatten() {
            let host = host.clone();
            thread::spawn(move || {
                let mut incoming = incoming;
                let Ok(mut outgoing) = TcpStream::connect(&host) else {
                    return;
                };
                let copy = |from: &mut TcpStream, to: &mut TcpStream| {
                    let mut buf = [0u8; 8192];
                    while let Ok(n) = from.read(&mut buf) {
                        if n == 0 || to.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                };
                let mut back = incoming.try_clone().expect("clone");
                let mut forward = outgoing.try_clone().expect("clone");
                thread::spawn(move || copy(&mut back, &mut forward));
                copy(&mut outgoing, &mut incoming);
            });
        }
    });
    port
}

fn docker(args: &[&str]) -> String {
    let out = std::process::Command::new("docker")
        .args(args)
        .output()
        .expect("docker");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

impl Node {
    async fn start(args: &[&str], port: &str, auth: &str, probe: &str) -> Self {
        let publish = format!("127.0.0.1::{port}");
        let mut all = vec!["run", "-d", "--rm", "-p", publish.as_str()];
        all.extend_from_slice(args);
        let id = docker(&all);
        let mapped = docker(&["port", &id, port]);
        let host = mapped.lines().next().expect("port").to_string();
        let url = format!("http://{auth}{host}");
        // Bitcoin Core answers 404 for an unknown path, so the second source gets its own port.
        let second = relay(&host);
        let node = Self {
            rpc: Rpc::new("test", &url),
            urls: [url, format!("http://{auth}127.0.0.1:{second}")],
            id,
        };
        for _ in 0..150 {
            if node.rpc.call(probe, json!([])).await.is_ok() {
                return node;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        panic!("node did not start");
    }

    async fn bitcoin() -> Self {
        Self::start(
            &[
                "bitcoin/bitcoin:28.1",
                "bitcoind",
                "-regtest",
                "-fallbackfee=0.0001",
                "-rpcbind=0.0.0.0",
                "-rpcallowip=0.0.0.0/0",
                "-rpcuser=t",
                "-rpcpassword=t",
            ],
            "18443",
            "t:t@",
            "getblockcount",
        )
        .await
    }

    async fn anvil() -> Self {
        Self::start(
            &[
                "--entrypoint",
                "anvil",
                "ghcr.io/foundry-rs/foundry:stable",
                "--host",
                "0.0.0.0",
                "--chain-id",
                "31337",
            ],
            "8545",
            "",
            "eth_blockNumber",
        )
        .await
    }

    async fn call(&self, method: &str, params: Value) -> Value {
        self.rpc
            .call(method, params)
            .await
            .unwrap_or_else(|e| panic!("{e}"))
    }

    async fn text(&self, method: &str, params: Value) -> String {
        self.call(method, params)
            .await
            .as_str()
            .expect("text")
            .to_string()
    }

    async fn mine(&self, blocks: i32) {
        self.call("anvil_mine", json!([format!("0x{blocks:x}")]))
            .await;
    }

    async fn funder(&self) -> String {
        self.call("eth_accounts", json!([])).await[0]
            .as_str()
            .expect("account")
            .to_string()
    }

    async fn send(&self, tx: Value) -> String {
        let hash = self.text("eth_sendTransaction", json!([tx])).await;
        assert_eq!(self.receipt(&hash).await["status"], "0x1");
        hash
    }

    async fn receipt(&self, hash: &str) -> Value {
        for _ in 0..50 {
            let receipt = self.call("eth_getTransactionReceipt", json!([hash])).await;
            if !receipt.is_null() {
                return receipt;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("no receipt for {hash}");
    }

    async fn pay(&self, to: &str, wei: u128, memo: Option<&str>) -> String {
        let data: String = memo
            .unwrap_or("")
            .bytes()
            .map(|b| format!("{b:02x}"))
            .collect();
        let from = self.funder().await;
        self.send(json!({ "from": from, "to": to, "value": format!("0x{wei:x}"), "data": format!("0x{data}") }))
            .await
    }

    async fn ether(&self, address: &str) -> u128 {
        quantity(
            &self
                .text("eth_getBalance", json!([address, "latest"]))
                .await,
        )
    }
}

fn quantity(hex: &str) -> u128 {
    u128::from_str_radix(hex.trim_start_matches("0x"), 16).expect("quantity")
}

fn call_data(selector: &str, address: &str, amount: u128) -> String {
    format!("0x{selector}{:0>64}{amount:064x}", &address[2..])
}

fn coins(sats: u128) -> String {
    format!("{}.{:08}", sats / 100_000_000, sats % 100_000_000)
}

#[derive(Clone, Copy)]
struct Declared<'a> {
    token: &'a str,
    decimals: u8,
    network: &'a str,
    network_id: &'a str,
    contract: Option<&'a str>,
    pattern: &'a str,
    gas: u128,
    limit: u128,
    tolerance: u128,
    memo: bool,
}

impl Declared<'_> {
    fn policy(&self, staff: Uuid) -> NewAssetPolicy {
        NewAssetPolicy {
            gas_atoms: self.gas,
            hot_per_tx: self.limit,
            hot_daily: self.limit * 10,
            warm_per_tx: self.limit * 10,
            warm_daily: self.limit * 20,
            account_per_tx: self.limit * 100,
            account_daily: self.limit * 100,
            recon_tolerance_atoms: self.tolerance,
            address_pattern: self.pattern.to_string(),
            network: self.network.to_string(),
            network_id: self.network_id.to_string(),
            contract: self.contract.map(str::to_string),
            ..base_policy(self.token, staff, self.memo)
        }
    }

    fn declaration(&self) -> Declaration {
        Declaration::parse(self.network, self.network_id, self.contract).expect("declaration")
    }
}

/// Insert through the same SQL door the admin API uses.
async fn insert_pair(
    vn: &Vn,
    p: &NewAssetPolicy,
    declared: bool,
) -> std::result::Result<Uuid, sqlx::Error> {
    let pick = |v: &str| declared.then(|| v.to_string());
    sqlx::query_scalar(
        "SELECT asset_policy_insert_pair('vn',$1,$2,$3,$4::numeric,$5::numeric,$6::numeric,$7::numeric,$8::numeric,$9::numeric,$10::numeric,$11::numeric,$12::numeric,$13::numeric,$14,$15,$16,$17,$18,$19,$20,$21,$22,'chain test',$23,$24,$25)",
    )
    .bind(&p.token_ticker)
    .bind(p.confirmations_credit)
    .bind(p.confirmations_final)
    .bind(p.dust_atoms.to_string())
    .bind(p.min_withdrawal_atoms.to_string())
    .bind(p.gas_atoms.to_string())
    .bind(p.hot_per_tx.to_string())
    .bind(p.hot_daily.to_string())
    .bind(p.warm_per_tx.to_string())
    .bind(p.warm_daily.to_string())
    .bind(p.account_per_tx.to_string())
    .bind(p.account_daily.to_string())
    .bind(p.recon_tolerance_atoms.to_string())
    .bind(p.recon_max_age_seconds)
    .bind(p.requires_memo)
    .bind(&p.address_pattern)
    .bind(p.min_sources)
    .bind(p.announced_at)
    .bind(p.effective_at)
    .bind(p.opening)
    .bind(vn.staff)
    .bind(vn.staff_b)
    .bind(pick(&p.network))
    .bind(pick(&p.network_id))
    .bind(p.contract.clone().filter(|_| declared))
    .fetch_one(&vn.db().postgres)
    .await
}

async fn source(
    vn: &Vn,
    token: &str,
    name: &str,
    url: Option<&str>,
) -> std::result::Result<Uuid, sqlx::Error> {
    sqlx::query_scalar("SELECT chain_source_insert_ops('vn',$1,$2,$3,$4,'chain test',$5)")
        .bind(token)
        .bind(name)
        .bind(vn.staff)
        .bind(vn.staff_b)
        .bind(url)
        .fetch_one(&vn.db().postgres)
        .await
}

async fn enable(vn: &Vn, token: &str) -> std::result::Result<(), sqlx::Error> {
    sqlx::query("SELECT custody_enable_ops('vn',$1,$2,'chain test')")
        .bind(token)
        .bind(vn.staff_b)
        .execute(&vn.db().postgres)
        .await
        .map(|_| ())
}

async fn staffed() -> Vn {
    let vn = setup_vn().await;
    grant_role(vn.db(), vn.staff, vn.staff_b, "market").await;
    grant_role(vn.db(), vn.staff_b, vn.staff, "reconciliation").await;
    vn
}

async fn new_token(vn: &Vn, token: &str, decimals: u8) {
    vn.db()
        .create_token(token.to_string(), decimals, format!("{token} test"))
        .await
        .expect("token");
}

async fn effective(vn: &Vn, token: &str) -> policy::AssetPolicy {
    policy::effective_policy(&vn.db().postgres, venue::VN, token)
        .await
        .expect("policy")
        .expect("policy row")
}

/// Declare, add sources and cluster addresses, open custody and start the scan.
/// Returns `(hot, cold, treasury)`.
async fn open(vn: &Vn, d: &Declared<'_>, node: &Node) -> (String, String, String) {
    new_token(vn, d.token, d.decimals).await;
    insert_pair(vn, &d.policy(vn.staff), true)
        .await
        .expect("policy");
    assert!(source(vn, d.token, "none", None).await.is_err());
    source(vn, d.token, SOURCES[0], Some(&node.urls[0]))
        .await
        .expect("alpha");
    assert!(source(vn, d.token, "twin", Some(&node.urls[0]))
        .await
        .is_err());
    source(vn, d.token, SOURCES[1], Some(&node.urls[1]))
        .await
        .expect("beta");

    let policy = effective(vn, d.token).await;
    assert_eq!(
        Declaration::of(&policy).expect("declaration"),
        d.declaration()
    );
    let mut out = Vec::new();
    for tier in ["hot", "cold", "treasury"] {
        let (address, _) = adapter::cluster_address(vn.db(), &policy, tier)
            .await
            .expect("cluster address");
        let (stored, path) = adapter::accept_operating_address(vn.db(), d.token, tier, &address)
            .await
            .expect("accepted");
        sqlx::query(
            "SELECT operating_address_insert_ops('vn',$1,$2::wallet_tier,$3,$4,$5,'chain test',$6)",
        )
        .bind(d.token)
        .bind(tier)
        .bind(&stored)
        .bind(vn.staff)
        .bind(vn.staff_b)
        .bind(path)
        .execute(&vn.db().postgres)
        .await
        .expect("operating address");
        out.push(stored);
    }
    enable(vn, d.token).await.expect("enable");
    let recon = pass(vn, d.token).await;
    assert!(recon.clean, "{recon:?}");
    let treasury = out.pop().unwrap();
    let cold = out.pop().unwrap();
    (out.pop().unwrap(), cold, treasury)
}

async fn cluster(vn: &Vn, declared: &[&Declared<'_>]) -> LocalCluster {
    let mut ceiling = test_policy("unused", 1, 1, 1);
    ceiling.assets.clear();
    for d in declared {
        let mut one = test_policy(d.token, d.limit, d.limit * 10, d.gas)
            .assets
            .remove(0);
        one.chain = d.declaration();
        ceiling.assets.push(one);
    }
    let cluster = LocalCluster::deal(ceiling);
    keys::publish(vn.db(), &cluster.public_key())
        .await
        .expect("publish");
    cluster
}

/// One pass of a single token, surfacing errors that `tick_declared` only logs.
async fn pass(vn: &Vn, token: &str) -> ChainRecon {
    let chain = DeclaredChain::for_policy(&effective(vn, token).await).expect("chain");
    backend::custody::tick::tick_token(vn.db(), &chain, token)
        .await
        .expect("pass")
        .expect("recon")
}

async fn issue(vn: &Vn, session: &str, d: &Declared<'_>) -> (String, Option<String>) {
    let ask = || {
        vn.post(
            session,
            "/api/deposits/address",
            json!({ "token": d.token }),
        )
    };
    let first = ask().await;
    first.ok();
    let again = ask().await;
    again.ok();
    assert_eq!(first.body, again.body);
    let address = first.body["address"].as_str().expect("address").to_string();
    assert!(
        adapter::matches_pattern(&vn.db().postgres, d.pattern, &address)
            .await
            .expect("pattern")
    );
    let path: Option<String> = sqlx::query_scalar(
        "SELECT key_path FROM custody_addresses WHERE token_ticker = $1 AND address = $2",
    )
    .bind(d.token)
    .bind(&address)
    .fetch_one(&vn.db().postgres)
    .await
    .expect("stored");
    assert!(path.expect("key path").starts_with("deposit/"));
    (address, first.body["memo"].as_str().map(str::to_string))
}

/// Sign and broadcast one withdrawal. Returns `(id, hash, body, signature length)`.
async fn withdraw(
    vn: &Vn,
    cluster: &LocalCluster,
    session: &str,
    token: &str,
    amount: u128,
    to: &str,
) -> (Uuid, String, Envelope, usize) {
    // Staff may record an address in another case than the customer types it.
    let recorded = to.to_ascii_lowercase();
    withdrawals::screen_address(
        vn.db(),
        vn.staff,
        token,
        &recorded,
        "sanctions",
        "2026-12",
        "clear",
    )
    .await
    .expect("screening");
    cluster.allow(&recorded);
    let mut body = vn.withdrawal_body(Uuid::new_v4(), amount, to, true);
    body["token"] = json!(token);
    let reply = vn.post(session, "/api/withdrawals", body).await;
    reply.ok();
    assert_eq!(reply.body["status"], "approved", "{}", reply.body);
    let id = reply.id();
    pass(vn, token).await;
    let signed = signer::sign_withdrawal(vn.db(), cluster, id)
        .await
        .unwrap_or_else(|e| panic!("sign: {e} {}", cluster.audit_text()))
        .expect("attempt");
    pass(vn, token).await;
    assert_eq!(vn.withdrawal_status(id).await, "broadcast");
    let hash = withdrawals::get(vn.db(), id)
        .await
        .expect("get")
        .and_then(|w| w.tx_hash)
        .expect("hash");
    let envelope = Envelope::decode(&signed.tx_body).expect("envelope");
    (id, hash, envelope, signed.signature.len())
}

async fn sweep(
    vn: &Vn,
    cluster: &LocalCluster,
    token: &str,
    from: &str,
    to: &str,
    amount: u128,
) -> String {
    cluster.allow(to);
    let id =
        transfers::create_wallet_transfer(vn.db(), token, from, to, amount, vn.staff, vn.staff_b)
            .await
            .expect("transfer");
    pass(vn, token).await;
    signer::sign_wallet_transfer(vn.db(), cluster, id)
        .await
        .unwrap_or_else(|e| panic!("sign transfer: {e} {}", cluster.audit_text()));
    pass(vn, token).await;
    sqlx::query_scalar("SELECT tx_hash FROM wallet_transfers WHERE id = $1")
        .bind(id)
        .fetch_one(&vn.db().postgres)
        .await
        .expect("transfer hash")
}

#[tokio::test]
async fn other_family_cannot_open_custody_and_families_stay_apart() {
    let vn = staffed().await;
    let account = vn.approve_vn_individual("other", "001090000301").await;

    new_token(&vn, "ELSE", 6).await;
    let other = NewAssetPolicy {
        network: "other".into(),
        network_id: "solana-devnet".into(),
        ..base_policy("ELSE", vn.staff, false)
    };
    insert_pair(&vn, &other, true).await.expect("other policy");
    for name in SOURCES {
        source(&vn, "ELSE", name, None).await.expect("source");
    }
    for tier in ["hot", "cold", "treasury"] {
        policy::insert_operating_address(vn.db(), "ELSE", tier, &sim_address())
            .await
            .expect("address");
    }
    let refused = enable(&vn, "ELSE").await.expect_err("no adapter");
    assert!(
        refused.to_string().contains("CUSTODY_INCOMPLETE"),
        "{refused}"
    );
    let refused = addresses::deposit_address(vn.db(), &account, "ELSE").await;
    assert!(matches!(refused, Err(ExchangeError::CustodyIncomplete)));

    // Two tokens on two families, before any node is needed.
    let btc = Declared {
        token: "ONE",
        decimals: 8,
        network: "bitcoin",
        network_id: "bitcoin-regtest",
        contract: None,
        pattern: BTC_PATTERN,
        gas: 2_000,
        limit: 1_000_000,
        tolerance: 0,
        memo: false,
    };
    let evm = Declared {
        token: "TWO",
        decimals: 18,
        network: "evm",
        network_id: "eip155:31337",
        contract: None,
        pattern: EVM_PATTERN,
        gas: 21_000 * GWEI,
        limit: ETHER,
        tolerance: 0,
        memo: false,
    };
    for (d, family) in [(&btc, Family::Bitcoin), (&evm, Family::Evm)] {
        new_token(&vn, d.token, d.decimals).await;
        insert_pair(&vn, &d.policy(vn.staff), true)
            .await
            .expect("policy");
        let chain = DeclaredChain::for_policy(&effective(&vn, d.token).await).expect("chain");
        assert_eq!(chain.family(), family);
    }
    let sim = DeclaredChain::for_policy(&effective(&vn, BASE).await).expect("sim");
    assert_eq!(sim.family(), Family::Sim);
    assert!(vn
        .deposit_address(&account, BASE)
        .await
        .address
        .starts_with("sim1"));

    // A later row without a declaration keeps it.
    let soon = Utc::now() + Duration::minutes(5);
    let later = NewAssetPolicy {
        opening: false,
        announced_at: Utc::now(),
        effective_at: soon,
        ..btc.policy(vn.staff)
    };
    let id = insert_pair(&vn, &later, false).await.expect("inherit");
    let kept: String = sqlx::query_scalar("SELECT network_id FROM asset_policies WHERE id = $1")
        .bind(id)
        .fetch_one(&vn.db().postgres)
        .await
        .expect("later row");
    assert_eq!(kept, "bitcoin-regtest");

    // Wrong decimals and a pattern of another network are refused.
    new_token(&vn, "BAD", 6).await;
    assert!(insert_pair(
        &vn,
        &Declared {
            token: "BAD",
            ..btc
        }
        .policy(vn.staff),
        true
    )
    .await
    .is_err());
    let wrong = Declared {
        token: "BAD",
        pattern: EVM_PATTERN,
        ..btc
    };
    assert!(
        policy::insert_asset_policy(vn.db(), &wrong.policy(vn.staff))
            .await
            .is_err()
    );

    // Operating addresses must belong to the cluster, and no real address before custody opens.
    let _cluster = cluster(&vn, &[&btc, &evm]).await;
    let foreign = policy::insert_operating_address(vn.db(), "TWO", "hot", OUTSIDE).await;
    assert!(
        matches!(foreign, Err(ExchangeError::AddressInvalid)),
        "{foreign:?}"
    );
    let (hot, _) = adapter::cluster_address(vn.db(), &effective(&vn, "TWO").await, "hot")
        .await
        .expect("hot");
    let swapped = policy::insert_operating_address(vn.db(), "TWO", "cold", &hot).await;
    assert!(
        matches!(swapped, Err(ExchangeError::AddressInvalid)),
        "{swapped:?}"
    );
    policy::insert_operating_address(vn.db(), "TWO", "hot", &hot)
        .await
        .expect("hot");
    let moved = NewAssetPolicy {
        opening: false,
        announced_at: Utc::now(),
        effective_at: soon,
        network_id: "eip155:11155111".into(),
        ..evm.policy(vn.staff)
    };
    assert!(insert_pair(&vn, &moved, true).await.is_err());
    let early = addresses::deposit_address(vn.db(), &account, "TWO").await;
    assert!(matches!(early, Err(ExchangeError::CustodyDisabled)));

    // Tokens that are not open are left alone; the sim token still runs.
    let ran = backend::custody::tick_declared(vn.db())
        .await
        .expect("tick");
    assert_eq!(
        ran.iter().map(|r| r.token.as_str()).collect::<Vec<_>>(),
        [BASE]
    );
}

#[tokio::test]
async fn bitcoin_regtest_deposit_withdraw_and_sweep() {
    const FEE: u128 = 2_000;
    let vn = staffed().await;
    let node = Node::bitcoin().await;
    node.call("createwallet", json!(["outside"])).await;
    let miner = node.text("getnewaddress", json!([])).await;
    let mine = |n: i32| node.call("generatetoaddress", json!([n, miner]));
    mine(101).await;

    let d = Declared {
        token: "COIN",
        decimals: 8,
        network: "bitcoin",
        network_id: "bitcoin-regtest",
        contract: None,
        pattern: BTC_PATTERN,
        gas: FEE,
        limit: 50_000_000,
        tolerance: FEE,
        memo: false,
    };
    let cluster = cluster(&vn, &[&d]).await;
    let (hot, cold, treasury) = open(&vn, &d, &node).await;
    assert_eq!(
        node.call("validateaddress", json!([hot])).await["iswitness"],
        true
    );

    let account = vn.approve_vn_individual("btc", "001090000311").await;
    let session = vn.session("btc").await;
    let (address, _) = issue(&vn, &session, &d).await;
    assert!(address.starts_with("bcrt1p"), "{address}");

    node.call("sendtoaddress", json!([treasury, coins(1_000_000)]))
        .await;
    let deposit = 20_000_000u128;
    let tx = node
        .text("sendtoaddress", json!([address, coins(deposit)]))
        .await;
    mine(1).await;
    pass(&vn, "COIN").await;
    assert_eq!(vn.suspense_of(&tx).await, deposit as i128);
    assert_eq!(vn.available(account.id, "COIN").await, 0);

    // The deposit's block is replaced and the deposit is mined again one block later.
    let orphan = node.text("getbestblockhash", json!([])).await;
    node.call("invalidateblock", json!([orphan])).await;
    node.call("generateblock", json!([miner, []])).await;
    mine(FINAL_DEPTH).await;
    let recon = pass(&vn, "COIN").await;
    assert_eq!(vn.suspense_of(&tx).await, 0);
    assert_eq!(vn.available(account.id, "COIN").await, deposit);
    assert!(recon.clean, "{recon:?}");

    let to = node.text("getnewaddress", json!(["", "bech32"])).await;
    let (id, hash, body, signature) =
        withdraw(&vn, &cluster, &session, "COIN", 5_000_000, &to).await;
    assert!(matches!(body.funding, Funding::Bitcoin { .. }));
    assert_eq!(signature, 64, "one BIP340 signature");
    assert!(node
        .call("getrawmempool", json!([]))
        .await
        .as_array()
        .unwrap()
        .contains(&json!(hash)));
    mine(FINAL_DEPTH).await;
    let recon = pass(&vn, "COIN").await;
    assert_eq!(vn.withdrawal_status(id).await, "final");
    assert_eq!(vn.balance(account.id, "COIN").await, (15_000_000, 0, 0));
    assert_eq!(
        -net_credit(vn.db(), "network_fee", "COIN").await,
        FEE as i128
    );
    assert_eq!(recon.chain_gap, 0, "{recon:?}");
    let got = node.call("getreceivedbyaddress", json!([to, 1])).await;
    assert_eq!(got.as_f64(), Some(0.05));

    let moved = sweep(&vn, &cluster, "COIN", &hot, &cold, 3_000_000).await;
    mine(FINAL_DEPTH).await;
    let recon = pass(&vn, "COIN").await;
    assert_eq!(vn.transfer_status(&moved).await, None);
    assert_eq!(vn.available(account.id, "COIN").await, 15_000_000);
    assert_eq!(recon.chain_gap, -(FEE as i128), "{recon:?}");
    assert!(recon.clean, "{recon:?}");
    vn.assert_invariants().await;
}

#[tokio::test]
async fn evm_native_and_erc20_on_one_node() {
    let vn = staffed().await;
    let node = Node::anvil().await;
    let funder = node.funder().await;
    let deployed = node
        .send(json!({ "from": funder, "data": ERC20.trim() }))
        .await;
    let contract = node.receipt(&deployed).await["contractAddress"]
        .as_str()
        .expect("contract")
        .to_string();
    let mint = |to: &str, amount: u128| {
        node.send(
            json!({ "from": funder, "to": contract, "data": call_data("40c10f19", to, amount) }),
        )
    };
    let tokens = |who: &str| {
        let data = format!("0x70a08231{:0>64}", &who[2..]);
        let call = json!([{ "to": contract, "data": data }, "latest"]);
        let node = &node;
        async move { quantity(&node.text("eth_call", call).await) }
    };

    let native_fee = 21_000 * 5 * GWEI;
    let native = Declared {
        token: "GASX",
        decimals: 18,
        network: "evm",
        network_id: "eip155:31337",
        contract: None,
        pattern: EVM_PATTERN,
        gas: native_fee,
        limit: 5 * ETHER,
        tolerance: native_fee,
        memo: true,
    };
    let erc = Declared {
        token: "TOKN",
        decimals: 6,
        network: "evm",
        network_id: "eip155:31337",
        contract: Some(&contract),
        pattern: EVM_PATTERN,
        gas: 100_000 * 5 * GWEI,
        limit: 1_000_000_000,
        tolerance: 0,
        memo: false,
    };
    let cluster = cluster(&vn, &[&native, &erc]).await;
    let (hot, cold, treasury) = open(&vn, &native, &node).await;
    let (erc_hot, _, _) = open(&vn, &erc, &node).await;

    let account = vn.approve_vn_individual("evm", "001090000321").await;
    let session = vn.session("evm").await;
    let (address, memo) = issue(&vn, &session, &native).await;
    let (erc_address, _) = issue(&vn, &session, &erc).await;
    assert_ne!(address, erc_address);

    node.pay(&treasury, ETHER, None).await;
    let tx = node.pay(&address, 4 * ETHER, memo.as_deref()).await;
    let erc_tx = mint(&erc_address, 500_000_000).await;
    backend::custody::tick_declared(vn.db())
        .await
        .expect("tick");
    assert_eq!(vn.suspense_of(&tx).await, (4 * ETHER) as i128);
    assert_eq!(vn.suspense_of(&erc_tx).await, 500_000_000);
    node.mine(FINAL_DEPTH).await;
    for recon in backend::custody::tick_declared(vn.db())
        .await
        .expect("tick")
    {
        assert!(recon.clean, "{recon:?}");
    }
    assert_eq!(vn.available(account.id, "GASX").await, 4 * ETHER);
    assert_eq!(vn.available(account.id, "TOKN").await, 500_000_000);

    let shouted = format!("0x{}", OUTSIDE[2..].to_ascii_uppercase());
    let (id, hash, body, signature) =
        withdraw(&vn, &cluster, &session, "GASX", ETHER, &shouted).await;
    assert_eq!(body.funding, Funding::Evm { nonce: 0 });
    assert_eq!(signature, 65, "recoverable ECDSA signature");
    let receipt = node.receipt(&hash).await;
    let paid = quantity(receipt["gasUsed"].as_str().unwrap())
        * quantity(receipt["effectiveGasPrice"].as_str().unwrap());
    assert_eq!(node.ether(OUTSIDE).await, ETHER);
    node.mine(FINAL_DEPTH).await;
    let recon = pass(&vn, "GASX").await;
    assert_eq!(vn.withdrawal_status(id).await, "final");
    assert_eq!(
        -net_credit(vn.db(), "network_fee", "GASX").await,
        paid as i128
    );
    assert_eq!(recon.chain_gap, 0, "{recon:?}");

    let moved = sweep(&vn, &cluster, "GASX", &address, &hot, ETHER).await;
    assert_eq!(node.receipt(&moved).await["status"], "0x1");
    assert_eq!(node.ether(&hot).await, ETHER);
    assert_eq!(node.ether(&cold).await, 0);
    node.mine(FINAL_DEPTH).await;
    let recon = pass(&vn, "GASX").await;
    assert_eq!(vn.transfer_status(&moved).await, None);
    assert!(recon.clean && recon.chain_gap < 0, "{recon:?}");

    // The token sender needs native coin for its fee.
    node.pay(&erc_address, ETHER, None).await;
    pass(&vn, "TOKN").await;
    let (id, hash, body, _) = withdraw(&vn, &cluster, &session, "TOKN", 200_000_000, OUTSIDE).await;
    assert_eq!(body.contract.as_deref(), Some(contract.as_str()));
    assert_eq!(node.receipt(&hash).await["status"], "0x1");
    assert_eq!(tokens(OUTSIDE).await, 200_000_000);
    sweep(&vn, &cluster, "TOKN", &erc_address, &erc_hot, 100_000_000).await;
    assert_eq!(tokens(&erc_hot).await, 100_000_000);
    node.mine(FINAL_DEPTH).await;
    let recon = pass(&vn, "TOKN").await;
    assert_eq!(vn.withdrawal_status(id).await, "final");
    assert_eq!(vn.available(account.id, "TOKN").await, 300_000_000);
    assert!(recon.clean && recon.chain_gap == 0, "{recon:?}");
    vn.assert_invariants().await;
}
