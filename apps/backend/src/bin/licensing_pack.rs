//! `licensing_pack --out <dir outside the worktree>`
//!
//! The pack records empty assessment references. It does not claim an assessment result.

use std::path::PathBuf;

use anyhow::Result;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["out"])?;
    let out = PathBuf::from(flags.required("out")?);
    let material = backend::secrets::open(backend::secrets::Workload::Staff).await?;
    let db = backend::db::Db::connect_material(&material).await?;
    backend::ops::licensing_pack(&db, &out)
        .await
        .map_err(cli::coded)?;
    println!("wrote {}", out.display());
    Ok(())
}
