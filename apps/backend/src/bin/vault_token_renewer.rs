#[tokio::main]
async fn main() -> anyhow::Result<()> {
    env_logger::init();
    backend::secrets::renewer::run()
        .await
        .map_err(anyhow::Error::msg)
}
