"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { ArrowRight, LineChart } from "lucide-react";
import { useExchangeStore } from "@/lib/store";
import { useMarkets } from "@/lib/hooks";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { formatAtoms } from "@/lib/money";
import { useT } from "@/lib/i18n";
import { MarketBoard } from "@/components/markets/MarketBoard";
import { pageFrameClass } from "@/components/shell/PageFrame";
import { cn } from "@/lib/utils";

export default function HomePage() {
  const t = useT();
  const { markets, isLoading } = useMarkets();
  const tokens = useExchangeStore((state) => state.tokens);
  const preferred = markets.find((market) => market.id === "BTC/VND") ?? markets[0];
  const quote = preferred ? tokens[preferred.quote_ticker] : undefined;

  return (
    <main className={cn(pageFrameClass, "py-6 pb-[calc(1.5rem+3.5rem+env(safe-area-inset-bottom))] md:pb-8")}>
      <p className="text-sm text-text-dim">{t("home.tagline")}</p>
      {preferred && (
        <div className="mt-5 flex flex-wrap items-end justify-between gap-4 rounded-lg border border-line bg-surface px-4 py-5">
          <div>
            <div className="inline-flex items-center gap-2 text-sm text-text">
              <LineChart className="h-4 w-4 text-brand" />
              {preferred.id}
            </div>
            <div className="num mt-2 text-2xl font-semibold text-text">
              <HomePrice marketId={preferred.id} decimals={quote?.decimals ?? 0} />
              <span className="ml-2 text-sm font-normal text-text-dim">{preferred.quote_ticker}</span>
            </div>
          </div>
          <Link
            href={`/trade/${preferred.id}`}
            className="inline-flex items-center gap-2 rounded-md bg-up px-4 py-2 text-sm font-medium text-buy-ink transition-colors duration-150"
          >
            {t("home.trade")}
            <ArrowRight className="h-4 w-4" />
          </Link>
        </div>
      )}
      <section className="mt-8">
        <h2 className="mb-3 text-xl text-text">{t("home.pairs")}</h2>
        {isLoading ? (
          <p className="text-sm text-text-dim">{t("markets.loading")}</p>
        ) : markets.length === 0 ? (
          <p className="text-sm text-text-dim">{t("markets.empty")}</p>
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
