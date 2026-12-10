use std::collections::HashMap;
use std::sync::Mutex;

use backend::models::api::OrderCancelled;
use backend::models::domain::{Order, OrderType, Side, Trade};
use exchange_sdk::{ExchangeClient, OrderPlaced, WebSocketHandle};
use exchange_test_utils::TestServer;
use uuid::Uuid;

/// High-level test fixture for SDK testing
///
/// Provides a running test exchange with a pre-configured market and SDK client.
/// This is SDK-specific and uses the ExchangeClient to test the SDK functionality.
pub struct TestExchange {
    pub server: TestServer,
    pub client: ExchangeClient,
    pub market_id: String,
    pub base_ticker: String,
    pub quote_ticker: String,
    pub base_decimals: u32,
    pub quote_decimals: u32,
    sessions: Mutex<HashMap<String, (String, Uuid)>>,
}

impl TestExchange {
    /// Create a new test exchange with BTC/USDC market (default: 6 decimals each)
    ///
    /// # Example - Using helper methods (recommended)
    /// ```rust,ignore
    /// let fixture = TestExchange::new().await?;
    ///
    /// // Use helper methods to convert human-readable amounts
    /// fixture.create_user_with_balance(
    ///     "alice",
    ///     fixture.to_base_atoms(10.0),    // 10 BTC
    ///     fixture.to_quote_atoms(50000.0) // 50,000 USDC
    /// ).await?;
    ///
    /// // Place order with human-readable values
    /// fixture.client.place_order(
    ///     "alice".to_string(),
    ///     fixture.market_id.clone(),
    ///     Side::Sell,
    ///     OrderType::Limit,
    ///     fixture.price_to_atoms(50000.0).to_string(), // $50,000 per BTC
    ///     fixture.to_base_atoms(1.0).to_string(),      // 1 BTC
    ///     "sig".to_string(),
    /// ).await?;
    /// ```
    ///
    /// # Example - Using custom decimals
    /// ```rust,ignore
    /// // Create exchange with realistic decimals: BTC=8, USDC=6
    /// let fixture = TestExchange::with_market_and_decimals("BTC", "USDC", 8, 6).await?;
    ///
    /// // Helper methods automatically use the correct decimals!
    /// let one_btc = fixture.to_base_atoms(1.0);      // 100_000_000 atoms (8 decimals)
    /// let fifty_k_usdc = fixture.to_quote_atoms(50000.0); // 50_000_000_000 atoms (6 decimals)
    /// ```
    pub async fn new() -> anyhow::Result<Self> {
        Self::with_market("BTC", "USDC").await
    }

    /// Create a test exchange with a custom market
    pub async fn with_market(base: &str, quote: &str) -> anyhow::Result<Self> {
        Self::with_market_and_decimals(base, quote, 6, 6).await
    }

    /// Create a test exchange with custom market and custom decimals
    pub async fn with_market_and_decimals(
        base: &str,
        quote: &str,
        base_decimals: u32,
        quote_decimals: u32,
    ) -> anyhow::Result<Self> {
        let server = TestServer::start().await?;
        let client = ExchangeClient::new(&server.base_url);

        // Tokens and markets are test-tools admin routes, called with raw HTTP.
        post_admin(
            &server.base_url,
            serde_json::json!({
                "type": "create_token",
                "ticker": base,
                "decimals": base_decimals,
                "name": format!("{base} Token"),
            }),
        )
        .await?;
        post_admin(
            &server.base_url,
            serde_json::json!({
                "type": "create_token",
                "ticker": quote,
                "decimals": quote_decimals,
                "name": format!("{quote} Token"),
            }),
        )
        .await?;
        let market = post_admin(
            &server.base_url,
            serde_json::json!({
                "type": "create_market",
                "base_ticker": base,
                "quote_ticker": quote,
                "tick_size": "1000",
                "lot_size": "1000000",
                "min_size": "1000000",
                "maker_fee_bps": 10,
                "taker_fee_bps": 20,
                "max_slippage_bps": 500,
            }),
        )
        .await?;
        let market_id = market["market"]["id"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("create_market missing id"))?
            .to_string();

        Ok(Self {
            server,
            client,
            market_id,
            base_ticker: base.to_string(),
            quote_ticker: quote.to_string(),
            base_decimals,
            quote_decimals,
            sessions: Mutex::new(HashMap::new()),
        })
    }

    /// Issue a test-tools session and make later SDK calls act as this account.
    pub async fn login(&self, address: &str) -> anyhow::Result<Uuid> {
        if let Some((token, account_id)) = self
            .sessions
            .lock()
            .expect("sessions")
            .get(address)
            .cloned()
        {
            self.client.set_session_token(token);
            return Ok(account_id);
        }

        let issued = post_admin(
            &self.server.base_url,
            serde_json::json!({
                "type": "issue_session",
                "signing_address": address,
            }),
        )
        .await?;
        let token = issued["token"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("issue_session missing token"))?
            .to_string();
        let account_id = Uuid::parse_str(
            issued["account_id"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("issue_session missing account_id"))?,
        )?;
        self.sessions
            .lock()
            .expect("sessions")
            .insert(address.to_string(), (token.clone(), account_id));
        self.client.set_session_token(token);
        Ok(account_id)
    }

    pub async fn place(
        &self,
        address: &str,
        market_id: String,
        side: Side,
        order_type: OrderType,
        price: String,
        size: String,
    ) -> anyhow::Result<OrderPlaced> {
        self.login(address).await?;
        Ok(self
            .client
            .place_order(market_id, side, order_type, price, size)
            .await?)
    }

    pub async fn orders(
        &self,
        address: &str,
        market_id: Option<String>,
    ) -> anyhow::Result<Vec<Order>> {
        self.login(address).await?;
        Ok(self.client.get_orders(market_id).await?)
    }

    pub async fn balances(
        &self,
        address: &str,
    ) -> anyhow::Result<Vec<backend::models::domain::Balance>> {
        self.login(address).await?;
        Ok(self.client.get_balances().await?)
    }

    pub async fn trades(
        &self,
        address: &str,
        market_id: Option<String>,
    ) -> anyhow::Result<Vec<Trade>> {
        self.login(address).await?;
        Ok(self.client.get_trades(market_id).await?)
    }

    pub async fn cancel(&self, address: &str, order_id: String) -> anyhow::Result<OrderCancelled> {
        self.login(address).await?;
        Ok(self.client.cancel_order(order_id).await?)
    }

    /// Authenticate a socket as `address` and wait until the server accepts it.
    pub async fn authenticate_ws(
        &self,
        handle: &mut WebSocketHandle,
        address: &str,
    ) -> anyhow::Result<Uuid> {
        let account_id = self.login(address).await?;
        let token = self
            .client
            .session_token()
            .ok_or_else(|| anyhow::anyhow!("missing session"))?;
        handle.authenticate(&token)?;
        for _ in 0..20 {
            if let Some(msg) =
                tokio::time::timeout(std::time::Duration::from_millis(500), handle.recv())
                    .await
                    .ok()
                    .flatten()
            {
                if msg["type"] == "authed" {
                    return Ok(account_id);
                }
            }
        }
        anyhow::bail!("websocket auth was not acknowledged")
    }

    /// Create a user with starting balance (in atoms)
    ///
    /// Uses the admin faucet API to give users tokens, which also creates them if needed.
    pub async fn create_user_with_balance(
        &self,
        address: &str,
        base_amount: u128,
        quote_amount: u128,
    ) -> anyhow::Result<()> {
        // Use admin faucet to give tokens (this also creates user if needed)
        if base_amount > 0 {
            post_admin(
                &self.server.base_url,
                serde_json::json!({
                    "type": "faucet",
                    "signing_address": address,
                    "token_ticker": self.base_ticker,
                    "amount": base_amount.to_string(),
                }),
            )
            .await?;
        }
        if quote_amount > 0 {
            post_admin(
                &self.server.base_url,
                serde_json::json!({
                    "type": "faucet",
                    "signing_address": address,
                    "token_ticker": self.quote_ticker,
                    "amount": quote_amount.to_string(),
                }),
            )
            .await?;
        }

        Ok(())
    }

    /// Convert human-readable base token amount to atoms
    ///
    /// Example: `to_base_atoms(10.5)` with 6 decimals = 10_500_000 atoms
    ///
    /// # Usage in tests
    /// ```rust,ignore
    /// let fixture = TestExchange::with_market_and_decimals("BTC", "USDC", 8, 6).await?;
    ///
    /// // Instead of hardcoding: 100_000_000 atoms
    /// let btc_atoms = fixture.to_base_atoms(1.0); // Works with any decimal configuration!
    ///
    /// // Create user with 10 BTC
    /// fixture.create_user_with_balance("alice", fixture.to_base_atoms(10.0), 0).await?;
    /// ```
    pub fn to_base_atoms(&self, amount: f64) -> u128 {
        (amount * 10f64.powi(self.base_decimals as i32)) as u128
    }

    /// Convert human-readable quote token amount to atoms
    ///
    /// Example: `to_quote_atoms(50000.0)` with 6 decimals = 50_000_000_000 atoms
    pub fn to_quote_atoms(&self, amount: f64) -> u128 {
        (amount * 10f64.powi(self.quote_decimals as i32)) as u128
    }

    /// Convert base token atoms to human-readable amount
    ///
    /// Example: `from_base_atoms(10_500_000)` with 6 decimals = 10.5
    pub fn from_base_atoms(&self, atoms: u128) -> f64 {
        atoms as f64 / 10f64.powi(self.base_decimals as i32)
    }

    /// Convert quote token atoms to human-readable amount
    ///
    /// Example: `from_quote_atoms(50_000_000_000)` with 6 decimals = 50000.0
    pub fn from_quote_atoms(&self, atoms: u128) -> f64 {
        atoms as f64 / 10f64.powi(self.quote_decimals as i32)
    }

    /// Calculate price in atoms (quote atoms per whole base token)
    ///
    /// Example: `price_to_atoms(50000.0)` means 50000 USDC per 1 BTC
    /// With base_decimals=6: returns 50_000_000_000
    pub fn price_to_atoms(&self, price: f64) -> u128 {
        (price * 10f64.powi(self.quote_decimals as i32)) as u128
    }
}

async fn post_admin(base_url: &str, body: serde_json::Value) -> anyhow::Result<serde_json::Value> {
    let response = reqwest::Client::new()
        .post(format!("{base_url}/api/admin"))
        .json(&body)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!("admin {status}: {text}");
    }
    Ok(serde_json::from_str(&text)?)
}
