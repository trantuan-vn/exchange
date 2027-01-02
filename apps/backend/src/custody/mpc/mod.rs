//! Onshore MPC adapter for hot withdrawal signing.
//!
//! Compiled only with `hot-signer`. The API process and `custodyd` do not include it, and the
//! matching engine does not call it. The `signer` process is the only client of the coordinator.
//! Participants are reached by the coordinator. Key shares stay on the participant that holds them.

mod book;
mod boot;
mod ceremony;
mod cluster;
mod http;
mod threshold;

pub use boot::{coordinator_main, keygen_main, participant_main};

pub use http::{coordinator_app, participant_app, serve, Coordinator, MpcSigner, Peer};

#[cfg(any(test, feature = "mpc-test"))]
pub use cluster::{test_policy, LocalCluster};

use std::net::IpAddr;
use std::path::{Path, PathBuf};

pub fn require_onshore_region(region: &str) -> Result<(), String> {
    match region.trim().to_ascii_lowercase().as_str() {
        "vn" | "vn-han" | "vn-hcm" | "vn-sgn" | "onprem" | "on-prem" => Ok(()),
        _ => Err("mpc region is outside Vietnam".to_string()),
    }
}

/// Coordinator and participant URLs stay on a private network. SaaS custody hosts are refused.
pub fn require_private_url(url: &str) -> Result<(), String> {
    let lower = url.trim().to_ascii_lowercase();
    const BANNED: &[&str] = &[
        "turnkey",
        "fireblocks",
        "dfns",
        "bitgo",
        "cobo",
        "copper.co",
        "amazonaws",
        "googleapis",
        "azure",
        "cloudhsm",
    ];
    if BANNED.iter().any(|name| lower.contains(name)) {
        return Err("mpc refuses a custody host outside Vietnam".to_string());
    }
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
        .ok_or_else(|| "mpc url must be http on the private network".to_string())?;
    if rest.contains('@') {
        return Err("mpc url refuses userinfo".to_string());
    }
    let hostport = rest.split('/').next().unwrap_or("");
    let host = if let Some(host) = hostport.strip_prefix('[') {
        host.split(']').next().unwrap_or("")
    } else {
        hostport
            .rsplit_once(':')
            .map(|(host, _)| host)
            .unwrap_or(hostport)
    };
    if host.is_empty() {
        return Err("mpc url has no host".to_string());
    }
    if host == "localhost" || host == "127.0.0.1" || host == "::1" || !host.contains('.') {
        return Ok(());
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) if ip.is_private() || ip.is_loopback() => Ok(()),
        _ => Err("mpc url is not on a private network".to_string()),
    }
}

pub fn require_bind(addr: &str, private_network: bool) -> Result<(), String> {
    let (host, port) = addr
        .rsplit_once(':')
        .ok_or_else(|| "mpc bind address needs a port".to_string())?;
    if port.parse::<u16>().is_err() {
        return Err("mpc bind port is not a number".to_string());
    }
    let host = host.trim_matches(['[', ']']);
    if host == "127.0.0.1" || host == "localhost" || host == "::1" {
        return Ok(());
    }
    if private_network && (host == "0.0.0.0" || host == "::") {
        return Ok(());
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) if ip.is_private() || ip.is_loopback() => Ok(()),
        _ => Err("mpc refuses a public bind address".to_string()),
    }
}

pub fn signer_forbidden(name: &str) -> bool {
    matches!(
        name,
        "HOT_KEY_FILE"
            | "MPC_SHARE_FILE"
            | "MPC_SHARE"
            | "MPC_SHARE_HEX"
            | "MPC_PARTICIPANT_URLS"
            | "MPC_PEER_TOKEN"
            | "MPC_PEER_TOKEN_FILE"
            | "MPC_CLIENT_TOKEN"
    )
}

pub fn refuse_worktree(path: &Path) -> Result<(), String> {
    let check = if path.exists() {
        path.canonicalize()
            .map_err(|error| format!("mpc path: {error}"))?
    } else {
        path.to_path_buf()
    };
    if let Some(root) = crate::custody::signer::git_worktree(&check) {
        return Err(format!(
            "refusing a path inside the git worktree {}",
            root.display()
        ));
    }
    Ok(())
}

pub fn read_secret_file(path: &Path) -> Result<String, String> {
    refuse_worktree(path)?;
    let text = std::fs::read_to_string(path).map_err(|error| format!("mpc file: {error}"))?;
    let text = text.trim().to_string();
    if text.len() < 32 {
        return Err("mpc secret file is shorter than 32 bytes".to_string());
    }
    if text.chars().any(|ch| ch.is_control() && ch != '\n') {
        return Err("mpc secret file is not a token".to_string());
    }
    Ok(text)
}

pub fn signer_from_env() -> Result<MpcSigner, String> {
    for (name, value) in std::env::vars() {
        if signer_forbidden(&name) && !value.is_empty() {
            return Err(format!("signer refuses {name}"));
        }
    }
    let region = std::env::var("MPC_REGION").map_err(|_| "MPC_REGION is not set".to_string())?;
    require_onshore_region(&region)?;
    let url = std::env::var("MPC_COORDINATOR_URL")
        .map_err(|_| "MPC_COORDINATOR_URL is not set".to_string())?;
    require_private_url(&url)?;
    let token_path = env_path("MPC_CLIENT_TOKEN_FILE")?;
    let public_path = env_path("MPC_PUBLIC_FILE")?;
    let token = read_secret_file(&token_path)?;
    let public_key = read_public(&public_path)?;
    MpcSigner::connect(&url, &token, public_key)
}

fn env_path(name: &str) -> Result<PathBuf, String> {
    let value = std::env::var(name).map_err(|_| format!("{name} is not set"))?;
    let path = PathBuf::from(value);
    refuse_worktree(&path)?;
    Ok(path)
}

pub fn read_public(path: &Path) -> Result<Vec<u8>, String> {
    refuse_worktree(path)?;
    let text = std::fs::read_to_string(path).map_err(|error| format!("mpc public: {error}"))?;
    let mut public_hex = None;
    let mut n = None;
    let mut t = None;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("public=") {
            public_hex = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("n=") {
            n = value.trim().parse::<usize>().ok();
        } else if let Some(value) = line.strip_prefix("t=") {
            t = value.trim().parse::<usize>().ok();
        }
    }
    if n != Some(threshold::PARTICIPANTS) || t != Some(threshold::THRESHOLD) {
        return Err("mpc public file is not 2-of-3".to_string());
    }
    let bytes = hex::decode(public_hex.ok_or("mpc public file has no point")?)
        .map_err(|_| "mpc public file is not hex")?;
    if bytes.len() != 33 {
        return Err("mpc public point is the wrong length".to_string());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_and_url_stay_onshore() {
        assert!(require_onshore_region("vn-hcm").is_ok());
        assert!(require_onshore_region("us-east-1").is_err());
        assert!(require_onshore_region("").is_err());
        assert!(require_private_url("http://127.0.0.1:8090").is_ok());
        assert!(require_private_url("http://mpc-coordinator:8090").is_ok());
        assert!(require_private_url("http://10.1.0.4:8090").is_ok());
        assert!(require_private_url("https://api.turnkey.com/v1").is_err());
        assert!(require_private_url("https://api.fireblocks.io").is_err());
        assert!(require_private_url("http://8.8.8.8:8090").is_err());
        assert!(require_private_url("http://evil.example/sign").is_err());
        assert!(require_bind("127.0.0.1:8090", false).is_ok());
        assert!(require_bind("0.0.0.0:8090", false).is_err());
        assert!(require_bind("0.0.0.0:8090", true).is_ok());
        assert!(signer_forbidden("HOT_KEY_FILE"));
        assert!(signer_forbidden("MPC_PARTICIPANT_URLS"));
        assert!(!signer_forbidden("MPC_COORDINATOR_URL"));
    }
}
