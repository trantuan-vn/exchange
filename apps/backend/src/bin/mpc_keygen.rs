//! One-shot dealer for the local 2-of-3 adapter. Writes shares and tokens outside the git
//! worktree, then exits. It does not keep the secret and it does not print share bytes.

use backend::kyc::cli;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::init();
    backend::custody::mpc::keygen_main().await
}
