use exchange_sdk::ExchangeClient;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let exchange_url =
        std::env::var("EXCHANGE_URL").unwrap_or_else(|_| "http://localhost:8888".to_string());
    let client = ExchangeClient::new(&exchange_url);

    println!("Checking orders on exchange at {exchange_url}\n");

    let mut all_orders = Vec::new();
    for address in ["maker_bot", "taker_bot"] {
        let issued = reqwest::Client::new()
            .post(format!("{exchange_url}/api/admin"))
            .json(&serde_json::json!({
                "type": "issue_session",
                "signing_address": address,
            }))
            .send()
            .await?
            .json::<serde_json::Value>()
            .await?;
        client.set_session_token(issued["token"].as_str().unwrap_or_default());
        all_orders.extend(client.get_orders(Some("BTC/USDC".to_string())).await?);
    }

    let open_orders: Vec<_> = all_orders
        .iter()
        .filter(|order| {
            order.status.to_string() == "pending" || order.status.to_string() == "partially_filled"
        })
        .collect();

    println!("Total open orders: {}\n", open_orders.len());

    let mut bids = 0;
    let mut asks = 0;
    let mut users = std::collections::HashSet::new();

    for order in &open_orders {
        users.insert(order.account_id);
        match order.side.to_string().as_str() {
            "buy" => bids += 1,
            "sell" => asks += 1,
            _ => {}
        }
    }

    println!("BUY orders: {bids}");
    println!("SELL orders: {asks}");
    println!("\nAccounts with open orders:");
    for user in &users {
        let user_orders = open_orders
            .iter()
            .filter(|order| order.account_id == *user)
            .count();
        println!("   - {user}: {user_orders} orders");
    }

    println!("\nBUY side (bids) - top 5:");
    for (i, order) in open_orders
        .iter()
        .filter(|order| order.side.to_string() == "buy")
        .take(5)
        .enumerate()
    {
        println!(
            "   #{}  Price: {:>10} Size: {:>10} Account: {}",
            i + 1,
            order.price,
            order.size,
            order.account_id
        );
    }

    println!("\nSELL side (asks) - top 5:");
    for (i, order) in open_orders
        .iter()
        .filter(|order| order.side.to_string() == "sell")
        .take(5)
        .enumerate()
    {
        println!(
            "   #{}  Price: {:>10} Size: {:>10} Account: {}",
            i + 1,
            order.price,
            order.size,
            order.account_id
        );
    }

    Ok(())
}
