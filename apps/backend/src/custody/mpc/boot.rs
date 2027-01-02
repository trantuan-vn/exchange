//! Process entry points for key generation, participants, and the coordinator.
//! Share files are created outside the git worktree and are never printed.

use std::io::Write;
use std::path::{Path, PathBuf};

use rand::rngs::OsRng;
use rand::RngCore;

use super::cluster::{self, Runtime};
use super::http::{self, Coordinator, Peer};
use super::threshold::{self, ParticipantNode, ShareBytes};
use super::{read_public, read_secret_file, refuse_worktree, require_bind, require_onshore_region};

fn boot<T>(result: Result<T, String>) -> anyhow::Result<T> {
    result.map_err(anyhow::Error::msg)
}

pub async fn keygen_main() -> anyhow::Result<()> {
    let region =
        std::env::var("MPC_REGION").map_err(|_| anyhow::anyhow!("MPC_REGION is not set"))?;
    boot(require_onshore_region(&region))?;
    let root = PathBuf::from(
        std::env::var("MPC_SHARE_ROOT")
            .map_err(|_| anyhow::anyhow!("MPC_SHARE_ROOT is not set"))?,
    );
    let public_path = PathBuf::from(
        std::env::var("MPC_PUBLIC_FILE")
            .map_err(|_| anyhow::anyhow!("MPC_PUBLIC_FILE is not set"))?,
    );
    let client_path = PathBuf::from(
        std::env::var("MPC_CLIENT_TOKEN_FILE")
            .map_err(|_| anyhow::anyhow!("MPC_CLIENT_TOKEN_FILE is not set"))?,
    );
    let peer_path = PathBuf::from(
        std::env::var("MPC_PEER_TOKEN_FILE")
            .map_err(|_| anyhow::anyhow!("MPC_PEER_TOKEN_FILE is not set"))?,
    );
    for path in [
        root.join("1").join("share"),
        root.join("2").join("share"),
        root.join("3").join("share"),
        public_path.clone(),
        client_path.clone(),
        peer_path.clone(),
    ] {
        boot(refuse_worktree(&path))?;
    }
    let shares: Vec<_> = (1..=3)
        .map(|index| root.join(index.to_string()).join("share"))
        .collect();
    let present = shares.iter().all(|path| path.exists())
        && public_path.exists()
        && client_path.exists()
        && peer_path.exists();
    if present {
        log::info!("mpc keygen already provisioned");
        return Ok(());
    }
    let any = shares.iter().any(|path| path.exists())
        || public_path.exists()
        || client_path.exists()
        || peer_path.exists();
    if any {
        anyhow::bail!("mpc keygen found a partial set and will not overwrite it");
    }
    let dealt = threshold::deal();
    for share in &dealt.shares {
        let path = root.join(share.index.to_string()).join("share");
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = format!(
            "mpc-share-v1\nindex={}\nshare={}\n",
            share.index,
            hex::encode(share.bytes)
        );
        private_create(&path, body.as_bytes())?;
    }
    let public_body = format!(
        "mpc-public-v1\nn={}\nt={}\npublic={}\n",
        threshold::PARTICIPANTS,
        threshold::THRESHOLD,
        hex::encode(&dealt.public)
    );
    if let Some(parent) = public_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    private_create(&public_path, public_body.as_bytes())?;
    private_create(&client_path, &token_file())?;
    private_create(&peer_path, &token_file())?;
    log::info!("mpc keygen wrote 3 shares");
    Ok(())
}

pub async fn participant_main() -> anyhow::Result<()> {
    let region =
        std::env::var("MPC_REGION").map_err(|_| anyhow::anyhow!("MPC_REGION is not set"))?;
    boot(require_onshore_region(&region))?;
    let index: u8 = std::env::var("MPC_INDEX")
        .map_err(|_| anyhow::anyhow!("MPC_INDEX is not set"))?
        .parse()
        .map_err(|_| anyhow::anyhow!("MPC_INDEX is not 1, 2, or 3"))?;
    if threshold::site_of(index).is_none() {
        anyhow::bail!("MPC_INDEX is not 1, 2, or 3");
    }
    let bind = std::env::var("MPC_BIND").map_err(|_| anyhow::anyhow!("MPC_BIND is not set"))?;
    let private_network = std::env::var("MPC_PRIVATE_NETWORK").ok().as_deref() == Some("1");
    boot(require_bind(&bind, private_network))?;
    let share_path = PathBuf::from(
        std::env::var("MPC_SHARE_FILE")
            .map_err(|_| anyhow::anyhow!("MPC_SHARE_FILE is not set"))?,
    );
    let public_path = PathBuf::from(
        std::env::var("MPC_PUBLIC_FILE")
            .map_err(|_| anyhow::anyhow!("MPC_PUBLIC_FILE is not set"))?,
    );
    let token_path = PathBuf::from(
        std::env::var("MPC_PEER_TOKEN_FILE")
            .map_err(|_| anyhow::anyhow!("MPC_PEER_TOKEN_FILE is not set"))?,
    );
    let share = read_share(&share_path, index)?;
    let public_key = boot(read_public(&public_path))?;
    let token = boot(read_secret_file(&token_path))?;
    let node = ParticipantNode::open(&share, &public_key)
        .ok_or_else(|| anyhow::anyhow!("mpc share did not open"))?;
    if node.index() != index {
        anyhow::bail!("mpc share index does not match MPC_INDEX");
    }
    log::info!("mpc participant {}", node.site());
    let app = http::participant_app(std::sync::Arc::new(tokio::sync::Mutex::new(node)), token);
    http::serve(&bind, app).await
}

pub async fn coordinator_main() -> anyhow::Result<()> {
    let region =
        std::env::var("MPC_REGION").map_err(|_| anyhow::anyhow!("MPC_REGION is not set"))?;
    boot(require_onshore_region(&region))?;
    let bind = std::env::var("MPC_BIND").map_err(|_| anyhow::anyhow!("MPC_BIND is not set"))?;
    let private_network = std::env::var("MPC_PRIVATE_NETWORK").ok().as_deref() == Some("1");
    boot(require_bind(&bind, private_network))?;
    let public_key = boot(read_public(&env_path("MPC_PUBLIC_FILE")?))?;
    let policy_text = std::fs::read_to_string(env_path("MPC_POLICY_FILE")?)?;
    let policy = boot(cluster::load_pause_text(&policy_text))?;
    let mut runtime = Runtime::new(policy);
    runtime.use_book();
    if let Ok(path) = std::env::var("MPC_PAUSE_FILE") {
        let path = PathBuf::from(path);
        boot(refuse_worktree(&path))?;
        runtime.set_pause_path(path);
    }
    let material = crate::secrets::open(crate::secrets::Workload::Coordinator)
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let book = book_with_retry(&material.postgres_url()).await?;
    let state_path = env_path("MPC_STATE_FILE")?;
    let audit_path = env_path("MPC_AUDIT_FILE")?;
    if state_path.exists() {
        boot(cluster::restore_records(
            &mut runtime,
            &std::fs::read_to_string(&state_path)?,
        ))?;
    }
    let peers = parse_peers(
        &std::env::var("MPC_PARTICIPANTS")
            .map_err(|_| anyhow::anyhow!("MPC_PARTICIPANTS is not set"))?,
    )?;
    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let coordinator = Coordinator {
        runtime,
        public_key,
        peers,
        client_token: boot(read_secret_file(&env_path("MPC_CLIENT_TOKEN_FILE")?))?,
        peer_token: boot(read_secret_file(&env_path("MPC_PEER_TOKEN_FILE")?))?,
        http: http_client,
        state_path: Some(state_path),
        audit_path: Some(audit_path),
        book: Some(book),
    };
    log::info!("mpc coordinator 2-of-3");
    let app = http::coordinator_app(std::sync::Arc::new(tokio::sync::Mutex::new(coordinator)));
    http::serve(&bind, app).await
}

fn parse_peers(text: &str) -> anyhow::Result<Vec<Peer>> {
    let mut peers = Vec::new();
    for part in text.split(',') {
        let (index, url) = part
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("MPC_PARTICIPANTS entries are index=url"))?;
        let index: u8 = index
            .trim()
            .parse()
            .map_err(|_| anyhow::anyhow!("MPC_PARTICIPANTS index is not a number"))?;
        if threshold::site_of(index).is_none() {
            anyhow::bail!("MPC_PARTICIPANTS index is not 1, 2, or 3");
        }
        boot(super::require_private_url(url.trim()))?;
        peers.push(Peer {
            index,
            url: url.trim().trim_end_matches('/').to_string(),
        });
    }
    peers.sort_by_key(|peer| peer.index);
    if peers.len() != 3 || peers.iter().map(|peer| peer.index).collect::<Vec<_>>() != vec![1, 2, 3]
    {
        anyhow::bail!("MPC_PARTICIPANTS must be indexes 1, 2, and 3");
    }
    Ok(peers)
}

fn read_share(path: &Path, expected: u8) -> anyhow::Result<ShareBytes> {
    boot(refuse_worktree(path))?;
    let text = std::fs::read_to_string(path)?;
    let mut index = None;
    let mut share = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("index=") {
            index = value.trim().parse::<u8>().ok();
        } else if let Some(value) = line.strip_prefix("share=") {
            share = Some(value.trim().to_string());
        }
    }
    if index != Some(expected) {
        anyhow::bail!("mpc share index does not match this participant");
    }
    let bytes = hex::decode(share.ok_or_else(|| anyhow::anyhow!("mpc share file has no share"))?)
        .map_err(|_| anyhow::anyhow!("mpc share file is not hex"))?;
    if bytes.len() != 32 {
        anyhow::bail!("mpc share is the wrong length");
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(ShareBytes {
        index: expected,
        bytes: out,
    })
}

async fn book_with_retry(url: &str) -> anyhow::Result<super::book::LiveBook> {
    let mut last = None;
    for _ in 0..90 {
        match super::book::LiveBook::connect(url).await {
            Ok(book) => return Ok(book),
            Err(error) => {
                last = Some(error);
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("mpc book is unavailable")))
}

fn env_path(name: &str) -> anyhow::Result<PathBuf> {
    let path =
        PathBuf::from(std::env::var(name).map_err(|_| anyhow::anyhow!("{name} is not set"))?);
    boot(refuse_worktree(&path))?;
    Ok(path)
}

fn token_file() -> Vec<u8> {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let mut out = hex::encode(bytes).into_bytes();
    out.push(b'\n');
    out
}

fn private_create(path: &Path, body: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(body)?;
    Ok(())
}
