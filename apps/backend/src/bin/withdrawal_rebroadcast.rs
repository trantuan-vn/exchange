//! `withdrawal_rebroadcast --actor-a <staff_uuid> --actor-b <staff_uuid> --withdrawal <uuid>`
//!
//! Two different staff on one command send a `dead` request again. Refused with
//! `PREVIOUS_ATTEMPT_LIVE` while any source still has an earlier hash.

use anyhow::Result;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor-a", "actor-b", "withdrawal"])?;
    let actor_a = flags.uuid("actor-a")?;
    let actor_b = flags.uuid("actor-b")?;
    let withdrawal = flags.uuid("withdrawal")?;
    let db = cli::connect_as_staff(actor_a).await?;
    let request = backend::custody::withdrawals::rebroadcast(&db, withdrawal, actor_a, actor_b)
        .await
        .map_err(cli::coded)?;
    println!("withdrawal {withdrawal}: {}", request.status);
    Ok(())
}
