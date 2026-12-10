/// Admin routes are test-tools only and are not part of the public SDK.
use exchange_test_utils::TestServer;

async fn post_admin(base_url: &str, body: serde_json::Value) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("{base_url}/api/admin"))
        .json(&body)
        .send()
        .await
        .expect("admin request")
}

#[tokio::test]
async fn test_admin_create_token() {
    let server = TestServer::start().await.expect("Failed to start server");
    let response = post_admin(
        &server.base_url,
        serde_json::json!({
            "type": "create_token",
            "ticker": "BTC",
            "decimals": 18,
            "name": "Bitcoin"
        }),
    )
    .await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap()
    );
}

#[tokio::test]
async fn test_admin_create_market() {
    let server = TestServer::start().await.expect("Failed to start server");
    for (ticker, name) in [("BTC", "Bitcoin"), ("USDC", "USD Coin")] {
        let response = post_admin(
            &server.base_url,
            serde_json::json!({
                "type": "create_token",
                "ticker": ticker,
                "decimals": 18,
                "name": name
            }),
        )
        .await;
        assert!(
            response.status().is_success(),
            "{}",
            response.text().await.unwrap()
        );
    }

    let response = post_admin(
        &server.base_url,
        serde_json::json!({
            "type": "create_market",
            "base_ticker": "BTC",
            "quote_ticker": "USDC",
            "tick_size": "1000",
            "lot_size": "1000000",
            "min_size": "1000000",
            "maker_fee_bps": 10,
            "taker_fee_bps": 20
        }),
    )
    .await;
    assert!(
        response.status().is_success(),
        "{}",
        response.text().await.unwrap()
    );
}
