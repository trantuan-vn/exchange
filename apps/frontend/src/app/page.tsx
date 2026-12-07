"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { useExchangeStore } from "@/lib/store";
import { useMarkets } from "@/lib/hooks";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { formatAtoms } from "@/lib/money";
import { MarketBoard } from "@/components/markets/MarketBoard";

export default function HomePage() {
  const { markets, isLoading } = useMarkets();
  const tokens = useExchangeStore((state) => state.tokens);
  const preferred = markets.find((market) => market.id === "BTC/VND") ?? markets[0];
  const quote = preferred ? tokens[preferred.quote_ticker] : undefined;

  return (
    <main className="mx-auto max-w-5xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="text-xl text-text">Sàn giao dịch tài sản mã hóa bằng VND.</h1>
      {preferred && (
        <div className="mt-6 flex flex-wrap items-end justify-between gap-4 rounded-lg border border-line bg-surface p-4">
          <div>
            <div className="text-sm text-text">{preferred.id}</div>
            <div className="num mt-1 text-2xl font-semibold text-text">
              <HomePrice marketId={preferred.id} decimals={quote?.decimals ?? 0} />
              <span className="ml-2 text-sm font-normal text-text-dim">{preferred.quote_ticker}</span>
            </div>
          </div>
          <Link href={`/trade/${preferred.id}`} className="rounded-md bg-up px-4 py-2 text-sm font-medium text-buy-ink">
            Giao dịch
          </Link>
        </div>
      )}
      <section className="mt-8">
        <h2 className="mb-3 text-xl text-text">Cặp giao dịch</h2>
        {isLoading ? (
          <p className="text-sm text-text-dim">Đang tải cặp.</p>
        ) : markets.length === 0 ? (
          <p className="text-sm text-text-dim">Chưa có cặp.</p>
        ) : (
          <MarketBoard markets={markets} />
        )}
      </section>
    </main>
  );
}

function HomePrice({ marketId, decimals }: { marketId: string; decimals: number }) {
  const client = useExchangeClient();
  const [atoms, setAtoms] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    const now = Math.floor(Date.now() / 1000);
    void client.rest
      .getCandles({ marketId, interval: "1m", from: now - 60 * 60 * 24 * 7, to: now, countBack: 1 })
      .then((candles) => {
        const close = candles.at(-1)?.close;
        if (!cancelled) setAtoms(close === undefined ? null : String(Math.round(close)));
      })
      .catch(() => {
        if (!cancelled) setAtoms(null);
      });
    return () => {
      cancelled = true;
    };
  }, [client, marketId]);
  return <span>{atoms ? formatAtoms(atoms, decimals) : "—"}</span>;
}
