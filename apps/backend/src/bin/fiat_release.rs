//! `fiat_release --actor <staff_uuid> --withdrawal <uuid>`
//!
//! Returns the lock of a VND withdrawal the bank rejected. Only for a request with a recorded
//! bank rejection; anything else is refused.

use anyhow::Result;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["actor", "withdrawal"])?;
    let actor = flags.uuid("actor")?;
    let withdrawal = flags.uuid("withdrawal")?;
    let db = cli::connect_as_staff(actor).await?;
    backend::fiat::release(&db, withdrawal, actor)
        .await
        .map_err(cli::coded)?;
    println!("withdrawal {withdrawal}: released");
    Ok(())
}
