//! `halt_clear --actor <staff_uuid> --token <ticker>`
//!
//! Reopens withdrawals and credits of one asset. Needs the latest reconciliation to be clean and
//! newer than the halt, and a non-system actor; otherwise `RECON_HALT` and the flags stay closed.

use anyhow::Result;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "token"])?;
    let actor = flags.uuid("actor")?;
    let token = flags.required("token")?.trim();
    let db = cli::connect_as_staff(actor).await?;
    backend::custody::policy::halt_clear(&db, token, actor)
        .await
        .map_err(cli::coded)?;
    println!("{token}: withdrawals and credits enabled");
    Ok(())
}
