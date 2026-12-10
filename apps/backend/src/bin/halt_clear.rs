//! `halt_clear --actor-a <staff_uuid> --actor-b <staff_uuid> --token <ticker>`
//!
//! Two reconciliation staff reopen withdrawals and credits of one asset. The latest
//! reconciliation must be clean and newer than the halt.

use anyhow::Result;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor-a", "actor-b", "token"])?;
    let actor_a = flags.uuid("actor-a")?;
    let actor_b = flags.uuid("actor-b")?;
    let token = flags.required("token")?.trim();
    let db = cli::connect_as_staff(actor_a).await?;
    backend::custody::policy::halt_clear(&db, token, actor_a, actor_b)
        .await
        .map_err(cli::coded)?;
    println!("{token}: withdrawals and credits enabled");
    Ok(())
}
