"use client";

import { useEffect, useState } from "react";
import { useForm } from "react-hook-form";
import { useExchangeStore } from "@/lib/store";
import { compareAtoms } from "@/lib/money";
import { placeAction } from "@/lib/place-action";
import { OrderTypeSelector } from "./OrderTypeSelector";
import { SideSelector } from "./SideSelector";
import { PriceInput } from "./PriceInput";
import { SizeInput } from "./SizeInput";
import { OrderSummary } from "./OrderSummary";
import { SubmitButton } from "./SubmitButton";
import { AvailableBalance } from "./AvailableBalance";
import { useMarketData, useOrderEstimate, useTradeFormSubmit, usePriceSelection } from "./hooks";
import { bindTradeKeys } from "./trade-keys";

type OrderSide = "buy" | "sell";
type OrderType = "limit" | "market";

interface TradeFormData {
  side: OrderSide;
  orderType: OrderType;
  price: string;
  size: string;
}

export function TradePanel() {
  const selectedMarketId = useExchangeStore((state) => state.selectedMarketId);
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const accountStatus = useExchangeStore((state) => state.accountStatus);
  const partyKind = useExchangeStore((state) => state.partyKind);
  const kycGate = useExchangeStore((state) => state.kycGate);
  const closeOnly = useExchangeStore((state) => state.closeOnly);

  const {
    watch,
    setValue,
    handleSubmit: rhfHandleSubmit,
  } = useForm<TradeFormData>({
    defaultValues: { side: "buy", orderType: "limit", price: "", size: "" },
  });
  const formData = watch();

  const {
    selectedMarket,
    baseToken,
    quoteToken,
    availableBase,
    availableQuote,
    availableBaseAtoms,
    availableQuoteAtoms,
    bestBid,
    bestAsk,
    bestBidAtoms,
    bestAskAtoms,
    lastTradePrice,
    priceDecimals,
  } = useMarketData();

  const estimateState = useOrderEstimate({
    price: formData.price,
    size: formData.size,
    side: formData.side,
    orderType: formData.orderType,
    market: selectedMarket,
    baseToken,
    quoteToken,
    bestBidAtoms,
    bestAskAtoms,
  });

  const { submitOrder, loading, success, error, clearError } = useTradeFormSubmit({
    selectedMarket,
    onSuccess: () => setValue("size", ""),
  });
  const [balanceError, setBalanceError] = useState<{ sentence: string; code?: string } | null>(null);

  usePriceSelection({
    orderType: formData.orderType,
    priceDecimals,
    selectedMarket,
    baseToken,
    quoteToken,
    setValue,
  });

  useEffect(() => {
    return bindTradeKeys({
      setSide: (side) => setValue("side", side),
      setOrderType: (orderType) => setValue("orderType", orderType),
    });
  }, [setValue]);

  const currentPrice =
    formData.orderType === "limit"
      ? parseFloat(formData.price) || null
      : (formData.side === "buy" ? bestAsk : bestBid) || lastTradePrice;

  if (!selectedMarketId || !selectedMarket || !baseToken || !quoteToken) {
    return (
      <div className="flex h-full items-center justify-center p-4">
        <p className="text-sm text-text-dim">Chọn một cặp để đặt lệnh</p>
      </div>
    );
  }

  const action = placeAction({
    isAuthenticated,
    kycGate,
    accountStatus,
    partyKind,
    closeOnly,
    marketStatus: selectedMarket.status,
    investorScope: selectedMarket.investor_scope,
    side: formData.side,
    baseTicker: baseToken.ticker,
  });
  const awaitingPreview = action.kind === "submit" && estimateState.status !== "ready";

  const onSubmit = () => {
    clearError();
    setBalanceError(null);
    if (action.kind !== "submit" || estimateState.status !== "ready") return;
    const estimate = estimateState.estimate;
    const short =
      (formData.side === "buy" && compareAtoms(estimate.quoteAmount, availableQuoteAtoms) > 0) ||
      (formData.side === "sell" && compareAtoms(estimate.sizeAtoms, availableBaseAtoms) > 0);
    if (short) {
      setBalanceError({ sentence: "Không đủ số dư.", code: "INSUFFICIENT_BALANCE" });
      return;
    }
    void submitOrder({
      side: formData.side,
      orderType: formData.orderType,
      priceAtoms: estimate.priceAtoms,
      sizeAtoms: estimate.sizeAtoms,
    });
  };

  return (
    <div className="flex h-full min-h-0 flex-col bg-surface">
      <OrderTypeSelector value={formData.orderType} onChange={(value) => setValue("orderType", value)} />
      <form onSubmit={rhfHandleSubmit(onSubmit)} className="flex min-h-0 flex-1 flex-col">
        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4">
          <SideSelector value={formData.side} onChange={(value) => setValue("side", value)} />
          <AvailableBalance
            side={formData.side}
            availableBaseAtoms={availableBaseAtoms}
            availableQuoteAtoms={availableQuoteAtoms}
            baseTicker={baseToken.ticker}
            quoteTicker={quoteToken.ticker}
            baseDecimals={baseToken.decimals}
            quoteDecimals={quoteToken.decimals}
            isAuthenticated={isAuthenticated}
          />
          {formData.orderType === "limit" ? (
            <PriceInput
              value={formData.price}
              onChange={(value) => setValue("price", value)}
              market={selectedMarket}
              quoteToken={quoteToken}
            />
          ) : (
            <p className="text-xs text-text-dim">Khớp với giá đang có trên sổ, trong trần lệch.</p>
          )}
          <SizeInput
            value={formData.size}
            onChange={(value) => setValue("size", value)}
            market={selectedMarket}
            baseToken={baseToken}
            quoteToken={quoteToken}
            side={formData.side}
            availableBase={availableBase}
            availableQuote={availableQuote}
            currentPrice={currentPrice}
            isAuthenticated={isAuthenticated}
          />
        </div>
        <div className="shrink-0 space-y-3 border-t border-line p-4">
          <OrderSummary state={estimateState} side={formData.side} quoteToken={quoteToken} baseToken={baseToken} />
          <SubmitButton
            action={action}
            loading={loading}
            awaitingPreview={awaitingPreview}
            error={balanceError ?? error}
            success={success}
          />
        </div>
      </form>
    </div>
  );
}
