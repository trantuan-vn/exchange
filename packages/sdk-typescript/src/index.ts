/**
 * Exchange SDK - TypeScript client for the exchange API
 *
 * @example
 * ```typescript
 * import { ExchangeClient } from '@exchange/sdk';
 *
 * const client = new ExchangeClient({
 *   restUrl: 'http://localhost:8888',
 *   wsUrl: 'ws://localhost:8888/ws',
 * });
 *
 * // REST API
 * const markets = await client.rest.getMarkets();
 *
 * // WebSocket
 * client.ws.connect();
 * client.ws.subscribe('Trades', { marketId: 'BTC/USDC' });
 * client.ws.on('trade', (message) => {
 *   console.log('New trade:', message.trade);
 * });
 * ```
 */

import { RestClient } from "./rest";
import type {
  Trade,
  Order,
  Balance,
  EnhancedTrade,
  EnhancedOrder,
  EnhancedBalance,
  EnhancedOrderbookLevel,
} from "./rest";
import { WebSocketClient } from "./websocket";
import type { UserBalanceUpdate } from "./websocket";
import type { OrderbookLevel, TradeData, ServerMessage, TransferEvent } from "./types/websocket";
import { CacheService } from "./cache";
import { EnhancementService } from "./enhancement";
import { ConsoleLogger, NoopLogger } from "./logger";
import type { Logger, LogLevel } from "./logger";

export { RestClient } from "./rest";
export { WebSocketClient } from "./websocket";
export { CacheService } from "./cache";
export { EnhancementService } from "./enhancement";
export { ConsoleLogger, NoopLogger } from "./logger";

export { SdkError, ApiError, WebSocketError, ValidationError } from "./errors";

// Export format utilities
export { toDisplayValue, toRawValue, formatNumber, formatPrice, formatSize } from "./format";

// Export calculator utilities
export {
  calculateMaxSize,
  calculatePercentageSize,
  roundToLotSize,
  roundToTickSize,
  getDecimalPlaces,
} from "./calculator";

// Export types
export type {
  Market,
  Token,
  Order,
  Trade,
  Balance,
  Side,
  OrderType,
  OrderStatus,
  Candle,
  CandlesResponse,
  EnhancedTrade,
  EnhancedOrder,
  EnhancedBalance,
  EnhancedOrderbookLevel,
  DepositAddress,
  Deposit,
  WithdrawalPreview,
  Withdrawal,
  Beneficiary,
  BankAccount,
  TransferPolicy,
} from "./rest";

export type {
  ClientMessage,
  ServerMessage,
  SubscriptionChannel,
  MessageHandler,
  OrderbookLevel,
  TradeData,
  OrderbookData,
  TransferEvent,
} from "./types/websocket";

export type { UserBalanceUpdate } from "./websocket";

export type { Logger, LogLevel } from "./logger";

// Re-export generated types for advanced usage
export type { components } from "./types/rest";

/**
 * Main Exchange SDK client
 */
export interface ExchangeClientConfig {
  restUrl: string;
  wsUrl: string;
  restTimeout?: number;
  wsReconnectDelays?: number[];
  wsPingInterval?: number;
  logLevel?: LogLevel;
  logger?: Logger;
}

export class ExchangeClient {
  public readonly rest: RestClient;
  public readonly ws: WebSocketClient;
  public readonly cache: CacheService;
  public readonly enhancer: EnhancementService;
  public readonly logger: Logger;

  private cacheInitPromise: Promise<void> | null = null;

  constructor(config: string | ExchangeClientConfig) {
    // Support both simple URL string and full config object
    const cfg =
      typeof config === "string"
        ? {
            restUrl: config,
            wsUrl: config.replace(/^http/, "ws") + "/ws",
          }
        : config;

    // Create shared services
    this.logger = cfg.logger ?? new ConsoleLogger({ level: cfg.logLevel ?? "info" });
    this.cache = new CacheService(this.logger);
    this.enhancer = new EnhancementService(this.cache);

    // Create clients with shared services
    this.rest = new RestClient({
      baseUrl: cfg.restUrl,
      timeout: cfg.restTimeout,
      cache: this.cache,
      enhancer: this.enhancer,
      logger: this.logger,
    });

    this.ws = new WebSocketClient({
      url: cfg.wsUrl,
      reconnectDelays: cfg.wsReconnectDelays,
      pingInterval: cfg.wsPingInterval,
      cache: this.cache,
      enhancer: this.enhancer,
      logger: this.logger,
    });

    // Initialize cache and connect WebSocket immediately
    this.initialize();
  }

  /**
   * Initialize the SDK (called automatically in constructor)
   * @private
   */
  private initialize(): void {
    // Start cache initialization
    this.initializeCache().catch((error) => {
      this.logger.error("Failed to initialize cache", error);
    });

    // Connect WebSocket
    this.ws.connect();
  }

  /**
   * Initialize the SDK cache with markets and tokens
   * Called automatically in constructor
   * @public - Can also be called manually to force refresh
   */
  async initializeCache(): Promise<void> {
    // If already initialized, return immediately
    if (this.cache.isReady()) {
      return;
    }

    // If initialization is in progress, wait for it
    if (this.cacheInitPromise) {
      return this.cacheInitPromise;
    }

    this.logger.info("Starting cache initialization...");

    // Start initialization
    this.cacheInitPromise = (async () => {
      try {
        await Promise.all([this.rest.getMarkets(), this.rest.getTokens()]);
        this.cache.markInitialized();
      } catch (error) {
        this.logger.error("Failed to initialize cache", error);
        this.cacheInitPromise = null; // Allow retry
        throw error;
      }
    })();

    return this.cacheInitPromise;
  }

  // ============================================================================
  // Convenience Methods - REST API
  // ============================================================================

  /**
   * Get all markets
   * Returns cached markets if available, otherwise fetches from API
   */
  getMarkets() {
    const cached = this.cache.getAllMarkets();
    if (cached.length > 0) {
      return Promise.resolve(cached);
    }
    return this.rest.getMarkets();
  }

  /**
   * Get a specific market
   * Checks cache first, then fetches from API if not found
   */
  getMarket(marketId: string) {
    const cached = this.cache.getMarket(marketId);
    if (cached) {
      return Promise.resolve(cached);
    }
    return this.rest.getMarket(marketId);
  }

  /**
   * Get all tokens
   * Returns cached tokens if available, otherwise fetches from API
   */
  getTokens() {
    const cached = this.cache.getAllTokens();
    if (cached.length > 0) {
      return Promise.resolve(cached);
    }
    return this.rest.getTokens();
  }

  /**
   * Get a specific token
   * Checks cache first, then fetches from API if not found
   */
  getToken(ticker: string) {
    const cached = this.cache.getToken(ticker);
    if (cached) {
      return Promise.resolve(cached);
    }
    return this.rest.getToken(ticker);
  }

  /**
   * Check if cache is ready (initialized with markets and tokens)
   */
  isCacheReady(): boolean {
    return this.cache.isReady();
  }

  /**
   * Get user balances
   */
  setSessionToken(token: string | null) {
    this.rest.setSessionToken(token);
    if (token) this.ws.authenticate(token);
  }

  /**
   * Get the signed-in account's balances
   */
  getBalances() {
    return this.rest.getBalances();
  }

  /**
   * Get the signed-in account's orders
   */
  getOrders(marketId?: string) {
    return this.rest.getOrders({ marketId });
  }

  /**
   * Get the signed-in account's trades
   */
  getTrades(marketId?: string) {
    return this.rest.getTrades({ marketId });
  }

  /**
   * Get candles (OHLCV data) for a market
   */
  getCandles(params: {
    marketId: string;
    interval: string;
    from: number;
    to: number;
    countBack?: number;
  }) {
    return this.rest.getCandles(params);
  }

  /**
   * Place an order
   */
  placeOrder(params: {
    marketId: string;
    side: "buy" | "sell";
    orderType: "limit" | "market";
    price: string;
    size: string;
  }) {
    return this.rest.placeOrder(params);
  }

  /**
   * Cancel an order owned by the signed-in account
   */
  cancelOrder(params: { orderId: string }) {
    return this.rest.cancelOrder(params);
  }

  /**
   * Cancel all orders for the signed-in account, optionally filtered by market
   */
  cancelAllOrders(params: { marketId?: string } = {}) {
    return this.rest.cancelAllOrders(params);
  }

  // ============================================================================
  // Convenience Methods - WebSocket (delegate to ws)
  // ============================================================================

  /**
   * Stream trades for a market
   */
  onTrades(marketId: string, handler: (trade: EnhancedTrade) => void) {
    return this.ws.onTrades(marketId, handler);
  }

  /**
   * Stream orderbook updates for a market
   */
  onOrderbook(
    marketId: string,
    handler: (update: { bids: EnhancedOrderbookLevel[]; asks: EnhancedOrderbookLevel[] }) => void
  ) {
    return this.ws.onOrderbook(marketId, handler);
  }

  /**
   * Stream order updates for a user
   */
  onUserOrders(handler: (order: { order_id: string; status: string; filled_size: string }) => void) {
    return this.ws.onUserOrders(handler);
  }

  /**
   * Stream trade updates for the signed-in account
   */
  onUserFills(handler: (trade: EnhancedTrade) => void) {
    return this.ws.onUserFills(handler);
  }

  /**
   * Stream balance updates for the signed-in account
   */
  onUserBalances(handler: (balance: UserBalanceUpdate) => void) {
    return this.ws.onUserBalances(handler);
  }

  /**
   * Status changes of the signed-in account's deposits and withdrawals
   */
  onTransfer(handler: (transfer: TransferEvent) => void) {
    return this.ws.onTransfer(handler);
  }

  /**
   * Disconnect all connections
   */
  disconnect(): void {
    this.ws.disconnect();
  }
}
