use anyhow::Result;
use backend::models::domain::Market;
use exchange_sdk::ExchangeClient;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use std::collections::VecDeque;
use std::str::FromStr;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

/// Caps the house bots must stay inside. Venue defaults match `venue_risk_caps`.
#[derive(Clone, Debug)]
pub struct VenueCaps {
    pub max_order_quote: u128,
    pub max_orders_per_minute: usize,
    pub max_open_orders: usize,
}

impl Default for VenueCaps {
    fn default() -> Self {
        Self {
            max_order_quote: 100_000_000,
            max_orders_per_minute: 30,
            max_open_orders: 50,
        }
    }
}

/// Sliding window so a mirror bot stays under the venue place-rate cap.
pub struct PlaceBudget {
    cap: usize,
    stamps: VecDeque<Instant>,
}

impl PlaceBudget {
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            stamps: VecDeque::new(),
        }
    }

    pub fn remaining(&mut self) -> usize {
        self.prune();
        self.cap.saturating_sub(self.stamps.len())
    }

    pub fn record(&mut self) {
        self.prune();
        self.stamps.push_back(Instant::now());
    }

    fn prune(&mut self) {
        let cutoff = Instant::now() - Duration::from_secs(60);
        while self.stamps.front().is_some_and(|stamp| *stamp < cutoff) {
            self.stamps.pop_front();
        }
    }
}

pub async fn load_caps(client: &ExchangeClient) -> VenueCaps {
    let Some(token) = client.session_token() else {
        return VenueCaps::default();
    };
    let response = reqwest::Client::new()
        .get(format!("{}/api/risk-limits", client.base_url()))
        .bearer_auth(token)
        .send()
        .await;
    let Ok(response) = response else {
        return VenueCaps::default();
    };
    if !response.status().is_success() {
        return VenueCaps::default();
    }
    let Ok(body) = response.json::<serde_json::Value>().await else {
        return VenueCaps::default();
    };
    let effective = body.get("effective").cloned().unwrap_or(body);
    VenueCaps {
        max_order_quote: parse_u128(effective.get("max_order_quote")).unwrap_or(100_000_000),
        max_orders_per_minute: parse_usize(effective.get("max_orders_per_minute")).unwrap_or(30),
        max_open_orders: parse_usize(effective.get("max_open_orders")).unwrap_or(50),
    }
}

fn parse_u128(value: Option<&serde_json::Value>) -> Option<u128> {
    match value? {
        serde_json::Value::String(text) => text.parse().ok(),
        serde_json::Value::Number(number) => number.as_u64().map(u128::from),
        _ => None,
    }
}

fn parse_usize(value: Option<&serde_json::Value>) -> Option<usize> {
    match value? {
        serde_json::Value::Number(number) => number.as_u64().map(|n| n as usize),
        serde_json::Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn atoms(value: Decimal, decimals: u8) -> Option<u128> {
    let multiplier = Decimal::from(10u128.checked_pow(u32::from(decimals))?);
    (value * multiplier).to_u128()
}

fn from_atoms(value: u128, decimals: u8) -> Decimal {
    let multiplier = Decimal::from(10u128.pow(u32::from(decimals)));
    Decimal::from(value) / multiplier
}

/// Snap a Hyperliquid price down to the market tick so the engine accepts it.
pub fn snap_price_to_tick(price: &str, tick_size: u128, quote_decimals: u8) -> Option<String> {
    if tick_size == 0 {
        return None;
    }
    let parsed = Decimal::from_str(price).ok()?;
    let price_atoms = atoms(parsed, quote_decimals)?;
    let snapped = price_atoms - (price_atoms % tick_size);
    if snapped == 0 {
        return None;
    }
    Some(from_atoms(snapped, quote_decimals).normalize().to_string())
}

/// Protection price for a house market order. Buys lift through the ask; sells hit through the bid.
pub fn market_protection_price(
    price: &str,
    buy: bool,
    tick_size: u128,
    quote_decimals: u8,
    slippage_bps: i32,
) -> Option<String> {
    if tick_size == 0 {
        return None;
    }
    let parsed = Decimal::from_str(price).ok()?;
    let price_atoms = atoms(parsed, quote_decimals)?;
    if price_atoms == 0 {
        return None;
    }
    let bps = slippage_bps.max(0) as u128;
    let adjusted = if buy {
        price_atoms.saturating_mul(10_000 + bps) / 10_000
    } else {
        let keep = 10_000u128.saturating_sub(bps.min(9_999));
        price_atoms.saturating_mul(keep) / 10_000
    };
    let snapped = if buy {
        let rem = adjusted % tick_size;
        if rem == 0 {
            adjusted
        } else {
            adjusted.saturating_add(tick_size - rem)
        }
    } else {
        adjusted - (adjusted % tick_size)
    };
    if snapped == 0 {
        return None;
    }
    Some(from_atoms(snapped, quote_decimals).normalize().to_string())
}

/// Clip size to lot, minimum, and the quote notional cap. `pad_bps` covers market-order lock price.
pub fn clip_size(
    price: &str,
    size: &str,
    base_decimals: u8,
    quote_decimals: u8,
    lot_size: u128,
    min_size: u128,
    max_order_quote: u128,
    pad_bps: u32,
) -> Option<String> {
    if lot_size == 0 || max_order_quote == 0 {
        return None;
    }
    let price_atoms = atoms(Decimal::from_str(price).ok()?, quote_decimals)?;
    if price_atoms == 0 {
        return None;
    }
    let padded = price_atoms.saturating_mul(10_000 + u128::from(pad_bps)) / 10_000;
    let padded = padded.max(1);
    let max_size = max_order_quote.saturating_mul(10u128.pow(u32::from(base_decimals))) / padded;
    let requested = atoms(Decimal::from_str(size).ok()?, base_decimals).unwrap_or(0);
    let mut clipped = requested.min(max_size);
    clipped -= clipped % lot_size;
    if clipped < min_size {
        return None;
    }
    Some(from_atoms(clipped, base_decimals).normalize().to_string())
}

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
