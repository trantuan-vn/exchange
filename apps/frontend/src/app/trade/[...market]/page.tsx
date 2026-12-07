"use client";

import { useEffect } from "react";
import { useParams } from "next/navigation";
import { useMarkets } from "@/lib/hooks";
import { useExchangeStore } from "@/lib/store";
import { TradeScreen } from "@/components/trade/TradeScreen";

export default function TradePage() {
  const params = useParams<{ market: string[] }>();
  const marketId = (params.market ?? []).map((part) => decodeURIComponent(part)).join("/");
  const { isLoading } = useMarkets();
  const market = useExchangeStore((state) => state.markets[marketId]);
  const selectMarket = useExchangeStore((state) => state.selectMarket);

  useEffect(() => {
    if (market) selectMarket(market.id);
  }, [market, selectMarket]);

  if (isLoading) return <p className="p-4 text-sm text-text-dim">Đang tải cặp.</p>;
  if (!market) return <p className="p-4 text-sm text-text">Không có cặp này</p>;
  return <TradeScreen marketId={market.id} />;
}
