//! `regulatory_report_build --month YYYY-MM --out <dir outside the worktree>`

use std::path::PathBuf;

use anyhow::Result;
use backend::kyc::cli::{self, Flags};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["month", "out"])?;
    let month = flags.required("month")?;
    let out = PathBuf::from(flags.required("out")?);
    let material = backend::secrets::open(backend::secrets::Workload::Staff).await?;
    let db = backend::db::Db::connect_material(&material).await?;
    backend::ops::regulatory_report(&db, month, &out)
        .await
        .map_err(cli::coded)?;
    println!("wrote {}", out.display());
    Ok(())
}
