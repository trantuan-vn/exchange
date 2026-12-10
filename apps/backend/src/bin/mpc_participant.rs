//! One MPC participant. Holds a single share and answers the coordinator on the private network.
//! It does not accept the signer token and it does not log the share.

use backend::kyc::cli;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::init();
    backend::custody::mpc::participant_main().await
}
