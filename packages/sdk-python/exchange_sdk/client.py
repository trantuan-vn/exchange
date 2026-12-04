"""REST API client for the exchange."""

from typing import Optional
from uuid import UUID, uuid4
import httpx

from .exceptions import APIError, ConnectionError, TimeoutError
from .types import (
    Balance,
    Candle,
    Market,
    Order,
    OrderCancelled,
    OrderPlaced,
    OrdersCancelled,
    OrderType,
    Side,
    Token,
    Trade,
)


class ExchangeClient:
    """REST API client for the exchange."""

    def __init__(self, base_url: str, timeout: float = 30.0):
        """
        Initialize the exchange client.

        Args:
            base_url: Base URL of the exchange API (e.g., "http://localhost:8001")
            timeout: Request timeout in seconds
        """
        self.base_url = base_url.rstrip("/")
        self.timeout = timeout
        self.session_token: Optional[str] = None
        self._client = httpx.AsyncClient(timeout=timeout)

    def set_session_token(self, token: Optional[str]) -> None:
        """Store the bearer token sent on private requests."""
        self.session_token = token

    def _headers(self) -> dict[str, str]:
        if not self.session_token:
            return {}
        return {"Authorization": f"Bearer {self.session_token}"}

    async def open_session(self, signing_address: str, nonce: str, issued_at: int, signature: str) -> dict:
        """Open a wallet-signed session and keep the bearer token."""
        response = await self._client.post(
            f"{self.base_url}/api/session",
            json={
                "signing_address": signing_address.lower(),
                "nonce": nonce,
                "issued_at": issued_at,
                "signature": signature,
            },
        )
        if response.status_code != 200:
            error = response.json()
            raise APIError(response.status_code, error.get("error", "Unknown error"))
        session = response.json()
        self.session_token = session["token"]
        return session

    async def close_session(self) -> None:
        """Revoke the current bearer token."""
        await self._client.request("DELETE", f"{self.base_url}/api/session", headers=self._headers())
        self.session_token = None

    async def close(self):
        """Close the HTTP client."""
        await self._client.aclose()

    async def __aenter__(self):
        return self

    async def __aexit__(self, exc_type, exc_val, exc_tb):
        await self.close()

    # ===== Health =====

    async def health(self) -> str:
        """Check API health."""
        response = await self._client.get(f"{self.base_url}/api/health")
        if response.status_code == 200:
            return response.text
        raise APIError(response.status_code, response.text)

    # ===== Info Endpoints =====

    async def get_token(self, ticker: str) -> Token:
        """Get token details."""
        response = await self._post_info({"type": "token_details", "ticker": ticker})
        return Token(**response["token"])

    async def get_market(self, market_id: str) -> Market:
        """Get market details."""
        response = await self._post_info({"type": "market_details", "market_id": market_id})
        return Market(**response["market"])

    async def get_markets(self) -> list[Market]:
        """Get all markets."""
        response = await self._post_info({"type": "all_markets"})
        return [Market(**m) for m in response["markets"]]

    async def get_tokens(self) -> list[Token]:
        """Get all tokens."""
        response = await self._post_info({"type": "all_tokens"})
        return [Token(**t) for t in response["tokens"]]

    # ===== User Endpoints =====

    async def get_orders(self, market_id: Optional[str] = None) -> list[Order]:
        """Get the signed-in account's orders."""
        request: dict = {"type": "orders"}
        if market_id:
            request["market_id"] = market_id

        response = await self._post_user(request)
        return [Order(**o) for o in response["orders"]]

    async def get_balances(self) -> list[Balance]:
        """Get the signed-in account's balances."""
        response = await self._post_user({"type": "balances"})
        return [Balance(**b) for b in response["balances"]]

    async def get_trades(self, market_id: Optional[str] = None) -> list[Trade]:
        """Get the signed-in account's trades."""
        request: dict = {"type": "trades"}
        if market_id:
            request["market_id"] = market_id

        response = await self._post_user(request)
        return [Trade(**t) for t in response["trades"]]

    # ===== Trade Endpoints =====

    async def place_order(
        self,
        market_id: str,
        side: Side,
        order_type: OrderType,
        price: str,
        size: str,
    ) -> OrderPlaced:
        """Place an order for the signed-in account."""
        request = {
            "type": "place_order",
            "command_id": str(uuid4()),
            "market_id": market_id,
            "side": side.value,
            "order_type": order_type.value,
            "price": price,
            "size": size,
        }

        response = await self._post_trade(request)
        return OrderPlaced(
            order=Order(**response["order"]), trades=[Trade(**t) for t in response["trades"]]
        )

    async def cancel_order(self, order_id: UUID) -> OrderCancelled:
        """Cancel an order owned by the signed-in account."""
        request = {
            "type": "cancel_order",
            "command_id": str(uuid4()),
            "order_id": str(order_id),
        }

        response = await self._post_trade(request)
        return OrderCancelled(**response)

    async def cancel_all_orders(self, market_id: Optional[str] = None) -> OrdersCancelled:
        """Cancel the signed-in account's orders, optionally filtered by market."""
        request: dict = {
            "type": "cancel_all_orders",
            "command_id": str(uuid4()),
        }
        if market_id:
            request["market_id"] = market_id

        response = await self._post_trade(request)
        return OrdersCancelled(**response)

    # ===== Rounding and Decimal Helpers =====

    @staticmethod
    def round_size_to_lot(size: int, lot_size: int) -> int:
        """
        Round a size to the nearest multiple of lot_size (rounds down).

        Args:
            size: Size in atoms
            lot_size: Lot size in atoms

        Returns:
            Rounded size
        """
        if lot_size == 0:
            return size
        return (size // lot_size) * lot_size

    async def place_order_with_rounding(
        self,
        market_id: str,
        side: Side,
        order_type: OrderType,
        price: str,
        size: str,
    ) -> OrderPlaced:
        """Place an order with automatic size rounding to lot_size."""
        # Get market details to find lot_size
        market = await self.get_market(market_id)

        # Parse size
        size_val = int(size)
        lot_size_val = int(market.lot_size)

        # Round size to lot_size
        rounded_size = self.round_size_to_lot(size_val, lot_size_val)

        # Check if rounded size is 0
        if rounded_size == 0:
            raise APIError(
                400,
                f"Size {size} is too small for lot_size {market.lot_size} (rounded to 0)",
            )

        # Place order with rounded size
        return await self.place_order(
            market_id=market_id,
            side=side,
            order_type=order_type,
            price=price,
            size=str(rounded_size),
        )

    async def place_order_decimal(
        self,
        market_id: str,
        side: Side,
        order_type: OrderType,
        price_decimal: str,
        size_decimal: str,
    ) -> OrderPlaced:
        """Place an order from human-readable decimal price and size."""
        from decimal import Decimal

        # Get market and token details
        market = await self.get_market(market_id)
        base_token = await self.get_token(market.base_ticker)
        quote_token = await self.get_token(market.quote_ticker)

        # Convert price from decimal to atoms using quote token decimals
        price_dec = Decimal(price_decimal)
        price_multiplier = Decimal(10) ** quote_token.decimals
        price_atoms = int(price_dec * price_multiplier)

        # Convert size from decimal to atoms using base token decimals
        size_dec = Decimal(size_decimal)
        size_multiplier = Decimal(10) ** base_token.decimals
        size_atoms = int(size_dec * size_multiplier)

        # Round size to lot_size
        lot_size_val = int(market.lot_size)
        rounded_size = self.round_size_to_lot(size_atoms, lot_size_val)

        # Check minimum size
        min_size_val = int(market.min_size)
        if rounded_size < min_size_val:
            raise APIError(
                400,
                f"Size {size_decimal} ({rounded_size} atoms) is below minimum {market.min_size} atoms",
            )

        # Place order with converted values
        return await self.place_order(
            market_id=market_id,
            side=side,
            order_type=order_type,
            price=str(price_atoms),
            size=str(rounded_size),
        )

    # ===== Candles Endpoints =====

    async def get_candles(
        self,
        market_id: str,
        interval: str,
        from_timestamp: int,
        to_timestamp: int,
        count_back: Optional[int] = None,
    ) -> list[Candle]:
        """
        Get OHLCV candles for a market.

        Args:
            market_id: Market ID
            interval: Candle interval (e.g., "1m", "5m", "1h", "1d")
            from_timestamp: Start timestamp (Unix seconds)
            to_timestamp: End timestamp (Unix seconds)
            count_back: Optional number of candles to return
        """
        request = {
            "market_id": market_id,
            "interval": interval,
            "from": from_timestamp,
            "to": to_timestamp,
        }
        if count_back is not None:
            request["count_back"] = count_back

        response = await self._post_candles(request)
        return [Candle(**c) for c in response["candles"]]

    # ===== Internal Helper Methods =====

    async def _post_info(self, request: dict) -> dict:
        """Make request to /api/info endpoint."""
        try:
            response = await self._client.post(f"{self.base_url}/api/info", json=request)
            if response.status_code == 200:
                return response.json()
            error = response.json()
            raise APIError(int(error.get("code", response.status_code)), error.get("error", "Unknown error"))
        except httpx.TimeoutException:
            raise TimeoutError("Request timed out")
        except httpx.ConnectError as e:
            raise ConnectionError(f"Connection failed: {e}")

    async def _post_user(self, request: dict) -> dict:
        """Make request to /api/user endpoint."""
        try:
            response = await self._client.post(
                f"{self.base_url}/api/user", json=request, headers=self._headers()
            )
            if response.status_code == 200:
                return response.json()
            error = response.json()
            raise APIError(int(error.get("code", response.status_code)), error.get("error", "Unknown error"))
        except httpx.TimeoutException:
            raise TimeoutError("Request timed out")
        except httpx.ConnectError as e:
            raise ConnectionError(f"Connection failed: {e}")

    async def _post_trade(self, request: dict) -> dict:
        """Make request to /api/trade endpoint."""
        try:
            response = await self._client.post(
                f"{self.base_url}/api/trade", json=request, headers=self._headers()
            )
            if response.status_code == 200:
                return response.json()
            error = response.json()
            raise APIError(int(error.get("code", response.status_code)), error.get("error", "Unknown error"))
        except httpx.TimeoutException:
            raise TimeoutError("Request timed out")
        except httpx.ConnectError as e:
            raise ConnectionError(f"Connection failed: {e}")

    async def _post_candles(self, request: dict) -> dict:
        """Make request to /api/candles endpoint."""
        try:
            response = await self._client.post(f"{self.base_url}/api/candles", json=request)
            if response.status_code == 200:
                return response.json()
            error = response.json()
            raise APIError(int(error.get("code", response.status_code)), error.get("error", "Unknown error"))
        except httpx.TimeoutException:
            raise TimeoutError("Request timed out")
        except httpx.ConnectError as e:
            raise ConnectionError(f"Connection failed: {e}")
