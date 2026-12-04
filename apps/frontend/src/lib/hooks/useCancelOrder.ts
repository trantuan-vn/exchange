/**
 * Hook for canceling orders
 */

import { useState, useCallback } from "react";
import { useExchangeClient } from "./useExchangeClient";

export function useCancelOrder() {
  const client = useExchangeClient();
  const [cancellingOrders, setCancellingOrders] = useState<Set<string>>(new Set());
  const [cancellingAll, setCancellingAll] = useState(false);

  const cancelOrder = useCallback(
    async (orderId: string) => {
      setCancellingOrders((prev) => new Set(prev).add(orderId));
      try {
        await client.cancelOrder({ orderId });
      } catch (err) {
        console.error("Failed to cancel order:", err);
        throw err;
      } finally {
        setCancellingOrders((prev) => {
          const next = new Set(prev);
          next.delete(orderId);
          return next;
        });
      }
    },
    [client]
  );

  const cancelAllOrders = useCallback(
    async (marketId?: string) => {
      setCancellingAll(true);
      try {
        await client.cancelAllOrders({ marketId });
      } catch (err) {
        console.error("Failed to cancel all orders:", err);
        throw err;
      } finally {
        setCancellingAll(false);
      }
    },
    [client]
  );

  return {
    cancelOrder,
    cancelAllOrders,
    cancellingOrders,
    cancellingAll,
  };
}
