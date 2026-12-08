//! `withdrawal_approve --actor <staff_uuid> --withdrawal <uuid>`
//!
//! One of the two warm approvals. The second distinct non-system approver moves the request to
//! `approved`; the same staff twice is `SELF_APPROVAL`.

use anyhow::Result;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "withdrawal"])?;
    let actor = flags.uuid("actor")?;
    let withdrawal = flags.uuid("withdrawal")?;
    let db = cli::connect_as_staff(actor).await?;
    let status = backend::custody::withdrawals::approve(&db, withdrawal, actor)
        .await
        .map_err(cli::coded)?;
    println!("withdrawal {withdrawal}: {status}");
    Ok(())
}
