//! `retention_export --from <rfc3339> --to <rfc3339> --out <dir outside the worktree>`

use std::path::PathBuf;

use anyhow::{anyhow, Result};
use backend::kyc::cli::{self, Flags};
use chrono::{DateTime, Utc};

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let flags = Flags::from_env(&["from", "to", "out"])?;
    let from = DateTime::parse_from_rfc3339(flags.required("from")?)
        .map_err(|error| anyhow!(error))?
        .with_timezone(&Utc);
    let to = DateTime::parse_from_rfc3339(flags.required("to")?)
        .map_err(|error| anyhow!(error))?
        .with_timezone(&Utc);
    let out = PathBuf::from(flags.required("out")?);
    let material = backend::secrets::open(backend::secrets::Workload::Staff).await?;
    let db = backend::db::Db::connect_material(&material).await?;
    backend::ops::retention_export(&db, from, to, &out)
        .await
        .map_err(cli::coded)?;
    println!("wrote {}", out.display());
    Ok(())
}
