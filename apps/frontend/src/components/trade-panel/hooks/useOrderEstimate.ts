"use client";

import { useEffect, useState } from "react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { alignNearest, decimalToAtoms } from "@/lib/money";
import type { Market, Token } from "@/lib/types/exchange";

interface OrderEstimateParams {
  price: string;
  size: string;
  side: "buy" | "sell";
  orderType: "limit" | "market";
  market: Market | undefined;
  baseToken: Token | undefined;
  quoteToken: Token | undefined;
  bestBidAtoms: string | null;
  bestAskAtoms: string | null;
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
  priceAtoms: string;
  sizeAtoms: string;
}

export type EstimateState =
  | { status: "idle"; estimate: null }
  | { status: "pending"; estimate: null }
  | { status: "ready"; estimate: OrderEstimate }
  | { status: "error"; estimate: null };

/**
 * Server estimate from POST /api/preview. Amounts stay integer atoms. While the request is in
 * flight the state is `pending` and no local product is shown.
 */
export function useOrderEstimate({
  price,
  size,
  side,
  orderType,
  market,
  baseToken,
  quoteToken,
  bestBidAtoms,
  bestAskAtoms,
}: OrderEstimateParams): EstimateState {
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const [state, setState] = useState<EstimateState>({ status: "idle", estimate: null });

  useEffect(() => {
    if (!isAuthenticated || !market || !baseToken || !quoteToken) {
      setState({ status: "idle", estimate: null });
      return;
    }
    const sizeAtoms = decimalToAtoms(size, baseToken.decimals);
    const priceAtoms =
      orderType === "limit"
        ? decimalToAtoms(price, quoteToken.decimals)
        : side === "buy"
          ? bestAskAtoms
          : bestBidAtoms;
    if (!sizeAtoms || !priceAtoms) {
      setState({ status: "idle", estimate: null });
      return;
    }
    const alignedPrice = orderType === "limit" ? alignNearest(priceAtoms, market.tick_size) : priceAtoms;
    const alignedSize = alignNearest(sizeAtoms, market.lot_size);
    if (alignedPrice === "0" || alignedSize === "0") {
      setState({ status: "idle", estimate: null });
      return;
    }

    let cancelled = false;
    setState({ status: "pending", estimate: null });
    const handle = window.setTimeout(() => {
      void client.rest
        .preview({
          marketId: market.id,
          side,
          orderType,
          price: alignedPrice,
          size: alignedSize,
        })
        .then((preview) => {
          if (cancelled) return;
          setState({
            status: "ready",
            estimate: {
              quoteAmount: preview.quote_amount,
              feeAmount: preview.fee_amount,
              feeToken: preview.fee_token,
              vatAmount: preview.vat_amount,
              taxAmount: preview.tax_amount,
              netQuote: preview.net_quote,
              taxTreatment: preview.tax_treatment,
              basis: preview.basis,
              priceAtoms: alignedPrice,
              sizeAtoms: alignedSize,
            },
          });
        })
        .catch(() => {
          if (!cancelled) setState({ status: "error", estimate: null });
        });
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
    bestBidAtoms,
    bestAskAtoms,
    client,
  ]);

  return state;
}
