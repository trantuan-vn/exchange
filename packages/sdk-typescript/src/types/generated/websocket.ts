export type WebSocketMessages =
  | {
      Client: ClientMessage;
    }
  | {
      Server: ServerMessage;
    };

export type ClientMessage =
  | {
      token: string;
      type: "auth";
    }
  | {
      key_id: string;
      signature: string;
      timestamp: number;
      type: "auth_api";
    }
  | {
      account_id?: string | null;
      channel: SubscriptionChannel;
      market_id?: string | null;
      type: "subscribe";
      user_address?: string | null;
    }
  | {
      account_id?: string | null;
      channel: SubscriptionChannel;
      market_id?: string | null;
      type: "unsubscribe";
      user_address?: string | null;
    }
  | {
      type: "ping";
    };
/**
 * Channel types for WebSocket subscriptions
 */

export type SubscriptionChannel = "trades" | "orderbook" | "user_fills" | "user_orders" | "user_balances";

export type ServerMessage =
  | {
      account_id: string;
      type: "authed";
    }
  | {
      account_id?: string | null;
      channel: SubscriptionChannel;
      market_id?: string | null;
      type: "subscribed";
    }
  | {
      account_id?: string | null;
      channel: SubscriptionChannel;
      market_id?: string | null;
      type: "unsubscribed";
    }
  | {
      market_seq?: number;
      trade: TradeData;
      type: "trade";
    }
  | {
      orderbook: OrderbookData;
      type: "orderbook";
    }
  | {
      close: string;
      high: string;
      low: string;
      market_id: string;
      open: string;
      timestamp: number;
      type: "candle";
      volume: string;
    }
  | {
      market_seq?: number;
      trade: PrivateTradeData;
      type: "user_fill";
    }
  | {
      filled_size: string;
      market_seq?: number;
      order_id: string;
      status: string;
      type: "user_order";
    }
  | {
      account_id: string;
      available: string;
      locked: string;
      token_ticker: string;
      type: "user_balance";
      updated_at: number;
      withdrawing?: string;
    }
  | {
      transfer: TransferEvent;
      type: "transfer";
    }
  | {
      code: string;
      message: string;
      type: "error";
    }
  | {
      type: "pong";
    };

export type Side = "buy" | "sell";

/**
 * Trade data for WebSocket messages (API layer with String fields)
 */

export interface TradeData {
  buyer_order_id: string;
  id: string;
  market_id: string;
  price: string;
  seller_order_id: string;
  side: Side;
  size: string;
  timestamp: number;
}

export interface OrderbookData {
  asks: PriceLevel[];
  bids: PriceLevel[];
  market_id: string;
}

export interface PriceLevel {
  price: string;
  size: string;
}
/**
 * Private fill payload. The subscriber is one side of the trade.
 */

export interface PrivateTradeData {
  buyer_account_id: string;
  buyer_order_id: string;
  id: string;
  market_id: string;
  price: string;
  seller_account_id: string;
  seller_order_id: string;
  side: Side;
  size: string;
  timestamp: number;
}
/**
 * A deposit or withdrawal of the authenticated owner changed status. Private, never on a public channel.
 */

export interface TransferEvent {
  /**
   * Integer string, atoms.
   */
  amount: string;
  id: string;
  /**
   * `deposit` or `withdrawal`.
   */
  kind: string;
  status: string;
  token_ticker: string;
  tx_hash?: string | null;
}
