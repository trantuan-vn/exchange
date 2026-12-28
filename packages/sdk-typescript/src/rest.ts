/**
 * REST API client for the exchange
 */

import type { components } from "./types/rest";
import { ApiError } from "./errors";
import type { CacheService, Market, Token } from "./cache";
import type {
  EnhancementService,
  EnhancedTrade,
  EnhancedOrder,
  EnhancedBalance,
  EnhancedOrderbookLevel,
  Order,
  Trade,
  Balance,
} from "./enhancement";
import type { Logger } from "./logger";

// Extract types from OpenAPI components
type InfoRequest = components["schemas"]["InfoRequest"];
type InfoResponse = components["schemas"]["InfoResponse"];
type UserRequest = components["schemas"]["UserRequest"];
type UserResponse = components["schemas"]["UserResponse"];
type TradeRequest = components["schemas"]["TradeRequest"];
type TradeResponse = components["schemas"]["TradeResponse"];
type CandlesRequest = components["schemas"]["CandlesRequest"];
type SessionRequest = components["schemas"]["SessionRequest"];
type SessionResponse = components["schemas"]["SessionResponse"];

// Re-export domain types for convenience
export type { Market, Token };
export type { EnhancedTrade, EnhancedOrder, EnhancedBalance, EnhancedOrderbookLevel, Order, Trade, Balance };

export type Side = components["schemas"]["Side"];
export type OrderType = components["schemas"]["OrderType"];
export type OrderStatus = components["schemas"]["OrderStatus"];
export type Candle = components["schemas"]["ApiCandle"];
export type CandlesResponse = components["schemas"]["CandlesResponse"];

export type DepositAddress = components["schemas"]["DepositAddressResponse"];
export type Deposit = components["schemas"]["ApiDeposit"];
export type WithdrawalPreview = components["schemas"]["WithdrawalPreviewResponse"];
export type Withdrawal = components["schemas"]["ApiWithdrawal"];
export type Beneficiary = components["schemas"]["ApiBeneficiary"];
export type BankAccount = components["schemas"]["ApiBankAccount"];
export type TransferPolicy = components["schemas"]["TransferPolicyResponse"];

export interface RestClientConfig {
  baseUrl: string;
  timeout?: number;
  cache: CacheService;
  enhancer: EnhancementService;
  logger: Logger;
}

export class RestClient {
  private baseUrl: string;
  private timeout: number;
  private cache: CacheService;
  private enhancer: EnhancementService;
  private logger: Logger;
  private sessionToken: string | null = null;

  constructor(config: RestClientConfig) {
    if (!config.baseUrl) {
      throw new Error("RestClient: baseUrl is required");
    }
    this.baseUrl = config.baseUrl.replace(/\/$/, ""); // Remove trailing slash
    this.timeout = config.timeout ?? 30000;
    this.cache = config.cache;
    this.enhancer = config.enhancer;
    this.logger = config.logger;
  }

  setSessionToken(token: string | null): void {
    this.sessionToken = token;
  }

  getSessionToken(): string | null {
    return this.sessionToken;
  }

  async openSession(request: SessionRequest): Promise<SessionResponse> {
    const session = await this.post<SessionResponse>("/api/session", request);
    this.sessionToken = session.token;
    return session;
  }

  async closeSession(): Promise<void> {
    await this.post<unknown>("/api/session", undefined, "DELETE");
    this.sessionToken = null;
  }

  // ===== Info Endpoints =====

  async getToken(ticker: string): Promise<Token> {
    const request: InfoRequest = { type: "token_details", ticker };
    const response = await this.post<InfoResponse>("/api/info", request);
    if (response.type !== "token_details") {
      throw new ApiError("Invalid response type", 500);
    }
    return response.token;
  }

  async getMarket(marketId: string): Promise<Market> {
    const request: InfoRequest = {
      type: "market_details",
      market_id: marketId,
    };
    const response = await this.post<InfoResponse>("/api/info", request);
    if (response.type !== "market_details") {
      throw new ApiError("Invalid response type", 500);
    }
    return response.market;
  }

  async getMarkets(): Promise<Market[]> {
    this.logger.info("Fetching markets...");
    const request: InfoRequest = { type: "all_markets" };
    const response = await this.post<InfoResponse>("/api/info", request);
    if (response.type !== "all_markets") {
      throw new ApiError("Invalid response type", 500);
    }

    // Cache markets for data enhancement
    this.cache.setMarkets(response.markets);

    return response.markets;
  }

  async getTokens(): Promise<Token[]> {
    this.logger.info("Fetching tokens...");
    const request: InfoRequest = { type: "all_tokens" };
    const response = await this.post<InfoResponse>("/api/info", request);
    if (response.type !== "all_tokens") {
      throw new ApiError("Invalid response type", 500);
    }

    // Cache tokens for data enhancement
    this.cache.setTokens(response.tokens);

    return response.tokens;
  }

  // ===== User Endpoints =====

  async getOrders(
    params: {
      marketId?: string;
      status?: OrderStatus;
      limit?: number;
    } = {}
  ): Promise<EnhancedOrder[]> {
    const request: UserRequest = {
      type: "orders",
      market_id: params.marketId,
      status: params.status,
      limit: params.limit,
    };
    const response = await this.post<UserResponse>("/api/user", request);
    if (response.type !== "orders") {
      throw new ApiError("Invalid response type", 500);
    }

    // Enhance orders with display values using each order's market_id
    return response.orders.map((order) => this.enhancer.enhanceOrder(order, order.market_id));
  }

  async getBalances(): Promise<EnhancedBalance[]> {
    const request: UserRequest = {
      type: "balances",
    };
    const response = await this.post<UserResponse>("/api/user", request);
    if (response.type !== "balances") {
      throw new ApiError("Invalid response type", 500);
    }

    // Enhance balances with display values
    return response.balances.map((balance) => this.enhancer.enhanceBalance(balance));
  }

  async getTrades(params: { marketId?: string; limit?: number } = {}): Promise<EnhancedTrade[]> {
    const request: UserRequest = {
      type: "trades",
      market_id: params.marketId,
      limit: params.limit,
    };
    const response = await this.post<UserResponse>("/api/user", request);
    if (response.type !== "trades") {
      throw new ApiError("Invalid response type", 500);
    }

    // Enhance trades with display values
    return response.trades.map((trade) => this.enhancer.enhanceTrade(trade));
  }

  // ===== Trade Endpoints =====

  /**
   * Round a size to the nearest multiple of lot_size (rounds down)
   */
  static roundSizeToLot(size: bigint, lotSize: bigint): bigint {
    if (lotSize === 0n) {
      return size;
    }
    return (size / lotSize) * lotSize;
  }

  /**
   * Round a size string to the nearest multiple of lot_size (rounds down)
   */
  static roundSizeToLotStr(size: string, lotSize: string): string {
    const sizeVal = BigInt(size);
    const lotSizeVal = BigInt(lotSize);
    const rounded = RestClient.roundSizeToLot(sizeVal, lotSizeVal);
    return rounded.toString();
  }

  async placeOrder(params: {
    marketId: string;
    side: Side;
    orderType: OrderType;
    price: string;
    size: string;
  }): Promise<{ order: EnhancedOrder; trades: EnhancedTrade[] }> {
    const request: TradeRequest = {
      type: "place_order",
      command_id: crypto.randomUUID(),
      market_id: params.marketId,
      side: params.side,
      order_type: params.orderType,
      price: params.price,
      size: params.size,
    };
    const response = await this.post<TradeResponse>("/api/trade", request);
    if (response.type !== "place_order") {
      throw new ApiError("Invalid response type", 500);
    }

    // Enhance the order and trades
    return {
      order: this.enhancer.enhanceOrder(response.order, params.marketId),
      trades: response.trades.map((trade) => this.enhancer.enhanceTrade(trade)),
    };
  }

  /**
   * Place an order with automatic size rounding to lot_size
   */
  async placeOrderWithRounding(params: {
    marketId: string;
    side: Side;
    orderType: OrderType;
    price: string;
    size: string;
  }): Promise<{ order: EnhancedOrder; trades: EnhancedTrade[] }> {
    // Get market details to find lot_size
    const market = await this.getMarket(params.marketId);

    // Parse size
    const sizeVal = BigInt(params.size);
    const lotSizeVal = BigInt(market.lot_size);

    // Round size to lot_size
    const roundedSize = RestClient.roundSizeToLot(sizeVal, lotSizeVal);

    // Check if rounded size is 0
    if (roundedSize === 0n) {
      throw new ApiError(`Size ${params.size} is too small for lot_size ${market.lot_size} (rounded to 0)`, 400);
    }

    // Place order with rounded size
    return this.placeOrder({
      ...params,
      size: roundedSize.toString(),
    });
  }

  /**
   * Place an order with human-readable decimal values (e.g., "0.5" BTC, "110000" USDC)
   * Automatically converts to atoms using token decimals from market config
   */
  async placeOrderDecimal(params: {
    marketId: string;
    side: Side;
    orderType: OrderType;
    priceDecimal: string; // Human-readable price (e.g., "110000.50")
    sizeDecimal: string; // Human-readable size (e.g., "0.5")
  }): Promise<{ order: EnhancedOrder; trades: EnhancedTrade[] }> {
    // Get market and token details
    const market = await this.getMarket(params.marketId);
    const baseToken = await this.getToken(market.base_ticker);
    const quoteToken = await this.getToken(market.quote_ticker);

    // Convert price from decimal to atoms using quote token decimals
    const priceDecimal = parseFloat(params.priceDecimal);
    const priceMultiplier = Math.pow(10, quoteToken.decimals);
    const priceAtoms = BigInt(Math.floor(priceDecimal * priceMultiplier));

    // Convert size from decimal to atoms using base token decimals
    const sizeDecimal = parseFloat(params.sizeDecimal);
    const sizeMultiplier = Math.pow(10, baseToken.decimals);
    const sizeAtoms = BigInt(Math.floor(sizeDecimal * sizeMultiplier));

    // Round size to lot_size
    const lotSizeVal = BigInt(market.lot_size);
    const roundedSize = RestClient.roundSizeToLot(sizeAtoms, lotSizeVal);

    // Check minimum size
    const minSizeVal = BigInt(market.min_size);
    if (roundedSize < minSizeVal) {
      throw new ApiError(
        `Size ${params.sizeDecimal} (${roundedSize} atoms) is below minimum ${market.min_size} atoms`,
        400
      );
    }

    // Place order with converted values
    return this.placeOrder({
      marketId: params.marketId,
      side: params.side,
      orderType: params.orderType,
      price: priceAtoms.toString(),
      size: roundedSize.toString(),
    });
  }

  async cancelOrder(params: { orderId: string }): Promise<{ orderId: string }> {
    const request: TradeRequest = {
      type: "cancel_order",
      command_id: crypto.randomUUID(),
      order_id: params.orderId,
    };
    const response = await this.post<TradeResponse>("/api/trade", request);
    if (response.type !== "cancel_order") {
      throw new ApiError("Invalid response type", 500);
    }
    return { orderId: response.order_id };
  }

  async cancelAllOrders(
    params: {
      marketId?: string;
    } = {}
  ): Promise<{ cancelledOrderIds: string[]; count: number }> {
    const request: TradeRequest = {
      type: "cancel_all_orders",
      command_id: crypto.randomUUID(),
      market_id: params.marketId,
    };
    const response = await this.post<TradeResponse>("/api/trade", request);
    if (response.type !== "cancel_all_orders") {
      throw new ApiError("Invalid response type", 500);
    }
    return {
      cancelledOrderIds: response.cancelled_order_ids,
      count: response.count,
    };
  }

  // ===== Fees / Preview (phase B) =====

  async getFees(marketId?: string): Promise<{
    current: {
      id: string | null;
      market_id: string | null;
      maker_fee_bps: string;
      taker_fee_bps: string;
      vat_bps: string;
      announced_at: string | null;
      effective_at: string | null;
    } | null;
    upcoming: Array<{
      id: string | null;
      market_id: string | null;
      maker_fee_bps: string;
      taker_fee_bps: string;
      vat_bps: string;
      announced_at: string | null;
      effective_at: string | null;
    }>;
  }> {
    const query = marketId ? `?market_id=${encodeURIComponent(marketId)}` : "";
    return this.get(`/api/fees${query}`);
  }

  async preview(params: { marketId: string; side: Side; orderType: OrderType; price: string; size: string }): Promise<{
    quote_amount: string;
    fee_amount: string;
    fee_token: string;
    vat_amount: string;
    tax_amount: string;
    net_quote: string | null;
    fee_schedule_id: string | null;
    tax_treatment: "withholding" | "cost_basis" | "none";
    basis: "limit" | "protection";
    as_of: string;
  }> {
    return this.post("/api/preview", {
      market_id: params.marketId,
      side: params.side,
      order_type: params.orderType,
      price: params.price,
      size: params.size,
    });
  }

  async previewDecimal(params: {
    marketId: string;
    side: Side;
    orderType: OrderType;
    priceDecimal: string;
    sizeDecimal: string;
  }): Promise<{
    quote_amount: string;
    fee_amount: string;
    fee_token: string;
    vat_amount: string;
    tax_amount: string;
    net_quote: string | null;
    fee_schedule_id: string | null;
    tax_treatment: "withholding" | "cost_basis" | "none";
    basis: "limit" | "protection";
    as_of: string;
  }> {
    const market = await this.getMarket(params.marketId);
    const baseToken = await this.getToken(market.base_ticker);
    const quoteToken = await this.getToken(market.quote_ticker);
    const priceAtoms = BigInt(Math.floor(parseFloat(params.priceDecimal) * Math.pow(10, quoteToken.decimals)));
    const sizeAtoms = BigInt(Math.floor(parseFloat(params.sizeDecimal) * Math.pow(10, baseToken.decimals)));
    return this.post("/api/preview", {
      market_id: params.marketId,
      side: params.side,
      order_type: params.orderType,
      price: priceAtoms.toString(),
      size: sizeAtoms.toString(),
    });
  }

  async getKycApplication(): Promise<{
    status: string;
    party_kind: string | null;
    application_id: string | null;
    submitted_at: string | null;
    decision: string | null;
    decision_reason: string | null;
    fields: Record<string, string>;
    beneficial_owners: Array<{
      full_name: string;
      id_kind: "national_id" | "passport";
      id_number: string;
      nationality?: string | null;
    }>;
    documents: Array<{
      document_id: string;
      kind: string;
      content_type: string;
      plaintext_sha256: string;
      byte_length: number;
      created_at: string;
    }>;
    uploaded_documents: Array<{
      document_id: string;
      kind: string;
      content_type: string;
      plaintext_sha256: string;
      byte_length: number;
      created_at: string;
    }>;
    close_only?: boolean;
    close_position?: boolean;
  }> {
    return this.get("/api/kyc/application");
  }

  async uploadKycDocument(kind: string, file: File): Promise<{ document_id: string; plaintext_sha256: string }> {
    const form = new FormData();
    form.append("kind", kind);
    form.append("file", file);
    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), this.timeout);
    const headers: Record<string, string> = {};
    if (this.sessionToken) {
      headers.Authorization = `Bearer ${this.sessionToken}`;
    }
    try {
      const response = await fetch(`${this.baseUrl}/api/kyc/documents`, {
        method: "POST",
        headers,
        body: form,
        signal: controller.signal,
      });
      clearTimeout(timeoutId);
      if (!response.ok) {
        const error = await response.json().catch(() => ({ error: response.statusText }));
        throw new ApiError(error.error || "Request failed", response.status, error.code);
      }
      return await response.json();
    } catch (error) {
      clearTimeout(timeoutId);
      if (error instanceof ApiError) throw error;
      throw new ApiError("Network error", 0, undefined, error);
    }
  }

  async submitKycApplication(body: Record<string, unknown>): Promise<{ application_id: string; status: string }> {
    return this.post("/api/kyc/applications", body);
  }

  async reopenKycApplication(): Promise<{ status: string }> {
    return this.post("/api/kyc/reopen", {});
  }

  async cancelKycEdit(): Promise<{ status: string }> {
    return this.post("/api/kyc/reopen/cancel", {});
  }

  // ===== Deposits / Withdrawals / VND (phase C) =====

  async postDepositAddress(params: { token: string }): Promise<DepositAddress> {
    return this.post("/api/deposits/address", { token: params.token });
  }

  async getDeposits(): Promise<Deposit[]> {
    const response = await this.get<components["schemas"]["DepositsResponse"]>("/api/deposits");
    return response.deposits;
  }

  async previewWithdrawal(params: { token: string; amount: string; destination?: string }): Promise<WithdrawalPreview> {
    return this.post("/api/withdrawals/preview", {
      token: params.token,
      amount: params.amount,
      destination: params.destination ?? null,
    });
  }

  async createWithdrawal(params: {
    command_id: string;
    token: string;
    amount: string;
    destination: string;
    purpose?: string | null;
    beneficiary?: Beneficiary | null;
  }): Promise<Withdrawal> {
    return this.post("/api/withdrawals", {
      command_id: params.command_id,
      token: params.token,
      amount: params.amount,
      destination: params.destination,
      purpose: params.purpose ?? null,
      beneficiary: params.beneficiary ?? null,
    });
  }

  async cancelWithdrawal(id: string): Promise<Withdrawal> {
    return this.post(`/api/withdrawals/${encodeURIComponent(id)}/cancel`, {});
  }

  async getWithdrawals(): Promise<Withdrawal[]> {
    const response = await this.get<components["schemas"]["WithdrawalsResponse"]>("/api/withdrawals");
    return response.withdrawals;
  }

  async getFiatReference(): Promise<components["schemas"]["FiatReferenceResponse"]> {
    return this.get("/api/fiat/reference");
  }

  async linkBankAccount(params: {
    account_number: string;
    holder_name: string;
    bank_code: string;
  }): Promise<BankAccount> {
    return this.post("/api/fiat/bank-accounts", {
      account_number: params.account_number,
      holder_name: params.holder_name,
      bank_code: params.bank_code,
    });
  }

  async getBankAccounts(): Promise<BankAccount[]> {
    const response = await this.get<components["schemas"]["BankAccountsResponse"]>("/api/fiat/bank-accounts");
    return response.accounts;
  }

  async getTransferPolicy(token: string): Promise<TransferPolicy> {
    return this.get(`/api/transfers/policy?token=${encodeURIComponent(token)}`);
  }

  // ===== Candles Endpoints =====

  async getCandles(params: {
    marketId: string;
    interval: string;
    from: number;
    to: number;
    countBack?: number;
  }): Promise<Candle[]> {
    const request: CandlesRequest = {
      market_id: params.marketId,
      interval: params.interval,
      from: params.from,
      to: params.to,
      count_back: params.countBack,
    };
    const response = await this.post<CandlesResponse>("/api/candles", request);
    return response.candles;
  }

  // ===== HTTP Helpers =====

  private async get<T>(path: string): Promise<T> {
    return this.request<T>(path, "GET");
  }

  private async post<T>(path: string, body: unknown, method: "POST" | "DELETE" = "POST"): Promise<T> {
    return this.request<T>(path, method, body);
  }

  private async request<T>(path: string, method: "GET" | "POST" | "DELETE", body?: unknown): Promise<T> {
    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), this.timeout);
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (this.sessionToken) {
      headers.Authorization = `Bearer ${this.sessionToken}`;
    }

    try {
      const response = await fetch(`${this.baseUrl}${path}`, {
        method,
        headers,
        body: body === undefined || method === "GET" ? undefined : JSON.stringify(body),
        signal: controller.signal,
      });

      clearTimeout(timeoutId);

      if (!response.ok) {
        const error = await response.json().catch(() => ({ error: response.statusText }));
        throw new ApiError(error.error || "Request failed", response.status, error.code);
      }

      return await response.json();
    } catch (error) {
      clearTimeout(timeoutId);
      if (error instanceof ApiError) {
        throw error;
      }
      throw new ApiError("Network error", 0, undefined, error);
    }
  }
}
