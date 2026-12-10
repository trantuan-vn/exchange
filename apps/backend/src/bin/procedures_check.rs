//! `procedures_check` exits 0 when every issued procedure matches its file.

use anyhow::Result;
use backend::kyc::cli;

#[tokio::main]
async fn main() -> Result<()> {
    cli::init();
    let material = backend::secrets::open(backend::secrets::Workload::Staff).await?;
    let db = backend::db::Db::connect_material(&material).await?;
    backend::ops::procedures_check(&db)
        .await
        .map_err(cli::coded)?;
    println!("procedures match");
    Ok(())
}
