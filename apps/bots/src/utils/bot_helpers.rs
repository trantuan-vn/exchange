use anyhow::Result;
use backend::models::domain::Market;
use exchange_sdk::ExchangeClient;
use tracing::{error, info, warn};

/// Fetch market configuration, credit test funds, and open a bearer session.
///
/// Faucet and session issuance go to `/api/admin`, which exists only on a
/// server built with `test-tools`. The public SDK does not expose those routes.
pub async fn fetch_market_and_faucet(
    client: &ExchangeClient,
    market_id: &str,
    user_address: &str,
) -> Result<Market> {
    let market = client.get_market(market_id).await?;

    info!(
        "Market: {} (base) / {} (quote)",
        market.base_ticker, market.quote_ticker
    );

    info!("Auto-fauceting initial funds for {}", user_address);
    let faucet_amount = "10000000000000000000000000";

    for token in [&market.base_ticker, &market.quote_ticker] {
        match admin_faucet(client.base_url(), user_address, token, faucet_amount).await {
            Ok(()) => info!("  Fauceted {} for {}", token, user_address),
            Err(e) => {
                warn!("  Faucet {} failed (may already be funded): {}", token, e);
            }
        }
    }

    let token = issue_session(client.base_url(), user_address).await?;
    client.set_session_token(token);

    Ok(market)
}

/// Credit more test funds when a place fails for lack of balance.
/// Returns true if a faucet request succeeded.
pub async fn auto_faucet_on_error(
    client: &ExchangeClient,
    user_address: &str,
    market: &Market,
    error_msg: &str,
) -> bool {
    if error_msg.contains("Insufficient balance") || error_msg.contains("insufficient") {
        warn!("Insufficient balance detected, auto-fauceting...");

        let tokens = if error_msg.contains(&market.base_ticker) {
            vec![&market.base_ticker]
        } else if error_msg.contains(&market.quote_ticker) {
            vec![&market.quote_ticker]
        } else {
            vec![&market.base_ticker, &market.quote_ticker]
        };

        let faucet_amount = "10000000000000000000000000";

        for token_name in tokens {
            match admin_faucet(client.base_url(), user_address, token_name, faucet_amount).await {
                Ok(()) => {
                    info!("Auto-fauceted {} for {}", token_name, user_address);
                    return true;
                }
                Err(e) => {
                    error!("Failed to auto-faucet {}: {}", token_name, e);
                }
            }
        }
    }

    false
}

async fn admin_faucet(
    base_url: &str,
    signing_address: &str,
    token_ticker: &str,
    amount: &str,
) -> Result<()> {
    let response = reqwest::Client::new()
        .post(format!("{base_url}/api/admin"))
        .json(&serde_json::json!({
            "type": "faucet",
            "signing_address": signing_address,
            "token_ticker": token_ticker,
            "amount": amount,
        }))
        .send()
        .await?;
    if response.status().is_success() {
        Ok(())
    } else {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("faucet {status}: {body}")
    }
}

async fn issue_session(base_url: &str, signing_address: &str) -> Result<String> {
    let response = reqwest::Client::new()
        .post(format!("{base_url}/api/admin"))
        .json(&serde_json::json!({
            "type": "issue_session",
            "signing_address": signing_address,
        }))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        anyhow::bail!("issue_session {status}: {body}");
    }
    let value: serde_json::Value = serde_json::from_str(&body)?;
    value["token"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| anyhow::anyhow!("issue_session missing token"))
}
