"use client";

import { useCallback, useState } from "react";
import { ApiError } from "@exchange/sdk";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { orderError } from "@/lib/labels";
import type { Market } from "@/lib/types/exchange";

interface UseTradeFormSubmitParams {
  selectedMarket: Market | undefined;
  onSuccess?: () => void;
}

export function useTradeFormSubmit({ selectedMarket, onSuccess }: UseTradeFormSubmitParams) {
  const client = useExchangeClient();
  const [loading, setLoading] = useState(false);
  const [success, setSuccess] = useState<string | null>(null);
  const [error, setError] = useState<{ sentence: string; code?: string } | null>(null);

  const submitOrder = useCallback(
    async (order: { side: "buy" | "sell"; orderType: "limit" | "market"; priceAtoms: string; sizeAtoms: string }) => {
      setError(null);
      setSuccess(null);
      if (!selectedMarket) {
        setError({ sentence: "Chưa có dữ liệu cặp." });
        return;
      }
      setLoading(true);
      try {
        await client.rest.placeOrder({
          marketId: selectedMarket.id,
          side: order.side,
          orderType: order.orderType,
          price: order.priceAtoms,
          size: order.sizeAtoms,
        });
        setSuccess("Đã vào sổ");
        onSuccess?.();
        window.setTimeout(() => setSuccess(null), 3000);
      } catch (err) {
        const code = err instanceof ApiError ? err.code : undefined;
        setError(orderError(code));
      } finally {
        setLoading(false);
      }
    },
    [selectedMarket, client, onSuccess]
  );

  return { submitOrder, loading, success, error, clearError: () => setError(null) };
}
