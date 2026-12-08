"use client";

import { useState } from "react";
import { BarChart3, Search } from "lucide-react";
import { useMarkets } from "@/lib/hooks";
import { useT } from "@/lib/i18n";
import { MarketBoard } from "@/components/markets/MarketBoard";

export default function MarketsPage() {
  const t = useT();
  const { markets, isLoading } = useMarkets();
  const [filter, setFilter] = useState("");

  return (
    <main className="mx-auto max-w-5xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="inline-flex items-center gap-2 text-xl text-text">
        <BarChart3 className="h-5 w-5 text-brand" />
        {t("markets.title")}
      </h1>
      <div className="relative mt-4 max-w-xs">
        <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-dim" />
        <input
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
          placeholder={t("markets.filter")}
          className="h-9 w-full rounded-md border border-line bg-surface-2 py-2 pl-9 pr-3 text-sm text-text outline-none"
        />
      </div>
      <div className="mt-4">
        {isLoading ? (
          <p className="text-sm text-text-dim">{t("markets.loading")}</p>
        ) : (
          <MarketBoard markets={markets} filter={filter} />
        )}
      </div>
    </main>
  );
}
