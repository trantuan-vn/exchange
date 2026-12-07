type Handlers = {
  setSide: (side: "buy" | "sell") => void;
  setOrderType: (orderType: "limit" | "market") => void;
};

let handlers: Handlers | null = null;

export function bindTradeKeys(next: Handlers): () => void {
  handlers = next;
  return () => {
    if (handlers === next) handlers = null;
  };
}

export function tradeKeys(): Handlers | null {
  return handlers;
}
