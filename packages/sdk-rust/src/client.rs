use crate::error::{SdkError, SdkResult};
use backend::models::{api::*, domain::*};
use reqwest::Client;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use uuid::Uuid;

/// REST API client for the exchange.
///
/// Reads and writes that belong to an account send `Authorization: Bearer`.
/// The public client does not call `/api/drip` or `/api/admin`.
#[derive(Clone)]
pub struct ExchangeClient {
    base_url: String,
    client: Client,
    bearer: Arc<RwLock<Option<String>>>,
}

impl ExchangeClient {
    /// Create a new client with the given base URL
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            client: Client::new(),
            bearer: Arc::new(RwLock::new(None)),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Remember a session token returned by `POST /api/session`.
    pub fn set_session_token(&self, token: impl Into<String>) {
        *self.bearer.write().expect("session lock") = Some(token.into());
    }

    pub fn clear_session(&self) {
        *self.bearer.write().expect("session lock") = None;
    }

    pub fn session_token(&self) -> Option<String> {
        self.bearer.read().expect("session lock").clone()
    }

    /// Health check
    pub async fn health(&self) -> SdkResult<String> {
        let url = format!("{}/api/health", self.base_url);
        let response = self.client.get(&url).send().await?;

        if response.status().is_success() {
            Ok(response.text().await?)
        } else {
            Err(SdkError::ApiError {
                status: response.status().as_u16(),
                message: response.text().await.unwrap_or_default(),
            })
        }
    }

    // ===== Info Endpoints =====

    /// Get token details
    pub async fn get_token(&self, ticker: &str) -> SdkResult<Token> {
        let request = InfoRequest::TokenDetails {
            ticker: ticker.to_string(),
        };
        let response = self.post_info(request).await?;

        match response {
            InfoResponse::TokenDetails { token } => Ok(token),
            _ => Err(SdkError::InvalidResponse(
                "Expected TokenDetails".to_string(),
            )),
        }
    }

    /// Get market details
    pub async fn get_market(&self, market_id: &str) -> SdkResult<Market> {
        let request = InfoRequest::MarketDetails {
            market_id: market_id.to_string(),
        };
        let response = self.post_info(request).await?;

        match response {
            InfoResponse::MarketDetails { market } => market
                .try_into()
                .map_err(|e| SdkError::InvalidResponse(format!("Failed to parse market: {}", e))),
            _ => Err(SdkError::InvalidResponse(
                "Expected MarketDetails".to_string(),
            )),
        }
    }

    /// Get all markets
    pub async fn get_markets(&self) -> SdkResult<Vec<Market>> {
        let request = InfoRequest::AllMarkets;
        let response = self.post_info(request).await?;

        match response {
            InfoResponse::AllMarkets { markets } => markets
                .into_iter()
                .map(|m| m.try_into())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| SdkError::InvalidResponse(format!("Failed to parse markets: {}", e))),
            _ => Err(SdkError::InvalidResponse("Expected AllMarkets".to_string())),
        }
    }

    /// Get all tokens
    pub async fn get_tokens(&self) -> SdkResult<Vec<Token>> {
        let request = InfoRequest::AllTokens;
        let response = self.post_info(request).await?;

        match response {
            InfoResponse::AllTokens { tokens } => Ok(tokens),
            _ => Err(SdkError::InvalidResponse("Expected AllTokens".to_string())),
        }
    }

    // ===== User Endpoints =====

    /// Get the authenticated account's orders
    pub async fn get_orders(&self, market_id: Option<String>) -> SdkResult<Vec<Order>> {
        let request = UserRequest::Orders {
            account_id: None,
            market_id,
            status: None,
            limit: None,
        };
        let response = self.post_user(request).await?;

        match response {
            UserResponse::Orders { orders } => orders
                .into_iter()
                .map(|o| o.try_into())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| SdkError::InvalidResponse(format!("Failed to parse orders: {}", e))),
            _ => Err(SdkError::InvalidResponse("Expected Orders".to_string())),
        }
    }

    /// Get the authenticated account's balances
    pub async fn get_balances(&self) -> SdkResult<Vec<Balance>> {
        let request = UserRequest::Balances { account_id: None };
        let response = self.post_user(request).await?;

        match response {
            UserResponse::Balances { balances } => balances
                .into_iter()
                .map(|b| b.try_into())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| SdkError::InvalidResponse(format!("Failed to parse balances: {}", e))),
            _ => Err(SdkError::InvalidResponse("Expected Balances".to_string())),
        }
    }

    /// Get the authenticated account's trades
    pub async fn get_trades(&self, market_id: Option<String>) -> SdkResult<Vec<Trade>> {
        let request = UserRequest::Trades {
            account_id: None,
            market_id,
            limit: None,
        };
        let response = self.post_user(request).await?;

        match response {
            UserResponse::Trades { trades } => trades
                .into_iter()
                .map(|t| t.try_into())
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| SdkError::InvalidResponse(format!("Failed to parse trades: {}", e))),
            _ => Err(SdkError::InvalidResponse("Expected Trades".to_string())),
        }
    }

    // ===== Trade Endpoints =====

    /// Round a size to the nearest multiple of lot_size (rounds down)
    pub fn round_size_to_lot(size: u128, lot_size: u128) -> u128 {
        if lot_size == 0 {
            return size;
        }
        (size / lot_size) * lot_size
    }

    /// Round a size string to the nearest multiple of lot_size (rounds down)
    pub fn round_size_to_lot_str(size: &str, lot_size: &str) -> SdkResult<String> {
        let size_val = size
            .parse::<u128>()
            .map_err(|e| SdkError::InvalidResponse(format!("Invalid size: {}", e)))?;
        let lot_size_val = lot_size
            .parse::<u128>()
            .map_err(|e| SdkError::InvalidResponse(format!("Invalid lot_size: {}", e)))?;

        let rounded = Self::round_size_to_lot(size_val, lot_size_val);
        Ok(rounded.to_string())
    }

    /// Place an order for the authenticated account. `command_id` is generated here.
    pub async fn place_order(
        &self,
        market_id: String,
        side: Side,
        order_type: OrderType,
        price: String,
        size: String,
    ) -> SdkResult<crate::OrderPlaced> {
        let request = TradeRequest::PlaceOrder {
            command_id: Uuid::new_v4(),
            market_id,
            side,
            order_type,
            price,
            size,
            account_id: None,
            signing_address: None,
            nonce: None,
            issued_at: None,
            signature: None,
        };
        let response = self.post_trade(request).await?;

        match response {
            TradeResponse::PlaceOrder { order, trades } => Ok(crate::OrderPlaced {
                order: order.try_into().map_err(|e| {
                    SdkError::InvalidResponse(format!("Failed to parse order: {}", e))
                })?,
                trades: trades
                    .into_iter()
                    .map(|t| t.try_into())
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| {
                        SdkError::InvalidResponse(format!("Failed to parse trades: {}", e))
                    })?,
            }),
            _ => Err(SdkError::InvalidResponse("Expected PlaceOrder".to_string())),
        }
    }

    /// Place an order with automatic size rounding to lot_size
    pub async fn place_order_with_rounding(
        &self,
        market_id: String,
        side: Side,
        order_type: OrderType,
        price: String,
        size: String,
    ) -> SdkResult<crate::OrderPlaced> {
        // Get market details to find lot_size
        let market = self.get_market(&market_id).await?;

        // Parse size
        let size_val = size
            .parse::<u128>()
            .map_err(|e| SdkError::InvalidResponse(format!("Invalid size: {}", e)))?;

        // Round size to lot_size
        let rounded_size = Self::round_size_to_lot(size_val, market.lot_size);

        // Skip if rounded size is 0
        if rounded_size == 0 {
            return Err(SdkError::InvalidResponse(format!(
                "Size {} is too small for lot_size {} (rounded to 0)",
                size, market.lot_size
            )));
        }

        // Place order with rounded size
        self.place_order(
            market_id,
            side,
            order_type,
            price,
            rounded_size.to_string(),
        )
        .await
    }

    /// Place an order with human-readable decimal values (e.g., "0.5" BTC, "110000" USDC)
    /// Automatically converts to atoms using token decimals from market config
    pub async fn place_order_decimal(
        &self,
        market_id: String,
        side: Side,
        order_type: OrderType,
        price_decimal: String, // Human-readable price (e.g., "110000.50")
        size_decimal: String,  // Human-readable size (e.g., "0.5")
    ) -> SdkResult<crate::OrderPlaced> {
        // Get market and token details
        let market = self.get_market(&market_id).await?;
        let base_token = self.get_token(&market.base_ticker).await?;
        let quote_token = self.get_token(&market.quote_ticker).await?;

        // Convert price from decimal to atoms using quote token decimals
        let price_dec = Decimal::from_str(&price_decimal)
            .map_err(|e| SdkError::InvalidResponse(format!("Invalid price: {}", e)))?;
        let price_multiplier = Decimal::from(10u128.pow(quote_token.decimals as u32));
        let price_atoms = price_dec * price_multiplier;
        let price_u128 = price_atoms.to_u128().ok_or_else(|| {
            SdkError::InvalidResponse(format!("Price overflow: {}", price_decimal))
        })?;

        // Convert size from decimal to atoms using base token decimals
        let size_dec = Decimal::from_str(&size_decimal)
            .map_err(|e| SdkError::InvalidResponse(format!("Invalid size: {}", e)))?;
        let size_multiplier = Decimal::from(10u128.pow(base_token.decimals as u32));
        let size_atoms = size_dec * size_multiplier;
        let size_u128 = size_atoms
            .to_u128()
            .ok_or_else(|| SdkError::InvalidResponse(format!("Size overflow: {}", size_decimal)))?;

        // Round size to lot_size
        let rounded_size = Self::round_size_to_lot(size_u128, market.lot_size);

        // Check minimum size
        if rounded_size < market.min_size {
            return Err(SdkError::InvalidResponse(format!(
                "Size {} ({} atoms) is below minimum {} atoms",
                size_decimal, rounded_size, market.min_size
            )));
        }

        // Place order with converted values
        self.place_order(
            market_id,
            side,
            order_type,
            price_u128.to_string(),
            rounded_size.to_string(),
        )
        .await
    }

    /// Open a session with a personal_sign of the session message.
    pub async fn open_session(
        &self,
        signing_address: String,
        nonce: String,
        issued_at: i64,
        signature: String,
    ) -> SdkResult<SessionResponse> {
        let url = format!("{}/api/session", self.base_url);
        let response = self
            .client
            .post(&url)
            .json(&SessionRequest {
                signing_address,
                nonce,
                issued_at,
                signature,
            })
            .send()
            .await?;
        let status = response.status();
        if status.is_success() {
            let session: SessionResponse = response.json().await?;
            self.set_session_token(session.token.clone());
            Ok(session)
        } else {
            Err(error_from_response(response).await)
        }
    }

    /// Revoke the bearer currently stored on this client.
    pub async fn close_session(&self) -> SdkResult<()> {
        let url = format!("{}/api/session", self.base_url);
        let response = self.authed(self.client.delete(&url)).send().await?;
        if response.status().is_success() {
            self.clear_session();
            Ok(())
        } else {
            Err(error_from_response(response).await)
        }
    }

    /// Cancel an order owned by the authenticated account
    pub async fn cancel_order(&self, order_id: String) -> SdkResult<OrderCancelled> {
        let request = TradeRequest::CancelOrder {
            command_id: Uuid::new_v4(),
            order_id,
            account_id: None,
            signing_address: None,
            nonce: None,
            issued_at: None,
            signature: None,
        };
        let response = self.post_trade(request).await?;

        match response {
            TradeResponse::CancelOrder { order_id } => Ok(OrderCancelled { order_id }),
            _ => Err(SdkError::InvalidResponse(
                "Expected CancelOrder".to_string(),
            )),
        }
    }

    /// Cancel all orders for the authenticated account, optionally filtered by market
    pub async fn cancel_all_orders(
        &self,
        market_id: Option<String>,
    ) -> SdkResult<OrdersCancelled> {
        let request = TradeRequest::CancelAllOrders {
            command_id: Uuid::new_v4(),
            market_id,
            account_id: None,
            signing_address: None,
            nonce: None,
            issued_at: None,
            signature: None,
        };
        let response = self.post_trade(request).await?;

        match response {
            TradeResponse::CancelAllOrders {
                cancelled_order_ids,
                count,
            } => Ok(OrdersCancelled {
                cancelled_order_ids,
                count,
            }),
            _ => Err(SdkError::InvalidResponse(
                "Expected CancelAllOrders".to_string(),
            )),
        }
    }

    // ===== Candles Endpoints =====

    /// Get OHLCV candles for a market
    pub async fn get_candles(
        &self,
        market_id: &str,
        interval: &str,
        from: i64,
        to: i64,
    ) -> SdkResult<Vec<ApiCandle>> {
        let request = CandlesRequest {
            market_id: market_id.to_string(),
            interval: interval.to_string(),
            from,
            to,
            count_back: None,
        };
        let response = self.post_candles(request).await?;

        // Return raw ApiCandles since domain Candle has DateTime which requires conversion
        // Users can convert as needed
        Ok(response.candles)
    }

    // ===== Internal Helper Methods =====

    fn authed(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self.bearer.read().expect("session lock").clone() {
            Some(token) => builder.header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {token}"),
            ),
            None => builder,
        }
    }

    async fn post_info(&self, request: InfoRequest) -> SdkResult<InfoResponse> {
        let url = format!("{}/api/info", self.base_url);
        let response = self.client.post(&url).json(&request).send().await?;
        if response.status().is_success() {
            Ok(response.json().await?)
        } else {
            Err(error_from_response(response).await)
        }
    }

    async fn post_user(&self, request: UserRequest) -> SdkResult<UserResponse> {
        let url = format!("{}/api/user", self.base_url);
        let response = self
            .authed(self.client.post(&url))
            .json(&request)
            .send()
            .await?;
        if response.status().is_success() {
            Ok(response.json().await?)
        } else {
            Err(error_from_response(response).await)
        }
    }

    async fn post_trade(&self, request: TradeRequest) -> SdkResult<TradeResponse> {
        let url = format!("{}/api/trade", self.base_url);
        let response = self
            .authed(self.client.post(&url))
            .json(&request)
            .send()
            .await?;
        if response.status().is_success() {
            Ok(response.json().await?)
        } else {
            Err(error_from_response(response).await)
        }
    }

    async fn post_candles(&self, request: CandlesRequest) -> SdkResult<CandlesResponse> {
        let url = format!("{}/api/candles", self.base_url);
        let response = self.client.post(&url).json(&request).send().await?;
        if response.status().is_success() {
            Ok(response.json().await?)
        } else {
            Err(error_from_response(response).await)
        }
    }
}

async fn error_from_response(response: reqwest::Response) -> SdkError {
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|item| item.as_str())
                .map(str::to_string)
        })
        .filter(|message| !message.is_empty())
        .unwrap_or(body);
    SdkError::ApiError { status, message }
}
