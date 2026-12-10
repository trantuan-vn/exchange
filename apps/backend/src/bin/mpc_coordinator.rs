//! MPC coordinator. Policy, quorum, and audit live here. This process has the public point
//! and no key share. It is the only process that calls participants.

use backend::kyc::cli;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::init();
    backend::custody::mpc::coordinator_main().await
}
