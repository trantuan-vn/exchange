"use client";

import { useEffect, useState } from "react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import type { Market, Token } from "@/lib/types/exchange";

interface OrderEstimateParams {
  price: string;
  size: string;
  side: "buy" | "sell";
  orderType: "limit" | "market";
  market: Market | undefined;
  baseToken: Token | undefined;
  quoteToken: Token | undefined;
  bestBid: number | null;
  bestAsk: number | null;
  lastTradePrice: number | null;
}

export interface OrderEstimate {
  quoteAmount: string;
  feeAmount: string;
  feeToken: string;
  vatAmount: string;
  taxAmount: string;
  netQuote: string | null;
  taxTreatment: "withholding" | "cost_basis" | "none";
  basis: "limit" | "protection";
}

/**
 * Server-side estimate via POST /api/preview. While waiting, returns null so the summary stays blank
 * instead of showing a float multiply.
 */
export function useOrderEstimate({
  price,
  size,
  side,
  orderType,
  market,
  baseToken,
  quoteToken,
  bestBid,
  bestAsk,
  lastTradePrice,
}: OrderEstimateParams): OrderEstimate | null {
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const [estimate, setEstimate] = useState<OrderEstimate | null>(null);

  useEffect(() => {
    if (!isAuthenticated || !market || !baseToken || !quoteToken) {
      setEstimate(null);
      return;
    }

    const priceNum = orderType === "limit" ? parseFloat(price) : (side === "buy" ? bestAsk : bestBid) || lastTradePrice || parseFloat(price);
    const sizeNum = parseFloat(size);
    if (!Number.isFinite(priceNum) || priceNum <= 0 || !Number.isFinite(sizeNum) || sizeNum <= 0) {
      setEstimate(null);
      return;
    }

    let cancelled = false;
    const handle = window.setTimeout(async () => {
      try {
        const preview = await client.rest.previewDecimal({
          marketId: market.id,
          side,
          orderType,
          priceDecimal: priceNum.toString(),
          sizeDecimal: sizeNum.toString(),
        });
        if (cancelled) return;
        setEstimate({
          quoteAmount: preview.quote_amount,
          feeAmount: preview.fee_amount,
          feeToken: preview.fee_token,
          vatAmount: preview.vat_amount,
          taxAmount: preview.tax_amount,
          netQuote: preview.net_quote,
          taxTreatment: preview.tax_treatment,
          basis: preview.basis,
        });
      } catch {
        if (!cancelled) setEstimate(null);
      }
    }, 150);

    return () => {
      cancelled = true;
      window.clearTimeout(handle);
    };
  }, [
    isAuthenticated,
    market,
    baseToken,
    quoteToken,
    price,
    size,
    side,
    orderType,
    bestBid,
    bestAsk,
    lastTradePrice,
    client,
  ]);

  return estimate;
}
