"use client";

import { useState } from "react";
import { BarChart3, Search } from "lucide-react";
import { useMarkets } from "@/lib/hooks";
import { useT } from "@/lib/i18n";
import { MarketBoard } from "@/components/markets/MarketBoard";
import { PageFrame } from "@/components/shell/PageFrame";

export default function MarketsPage() {
  const t = useT();
  const { markets, isLoading } = useMarkets();
  const [filter, setFilter] = useState("");

  return (
    <PageFrame
      icon={<BarChart3 />}
      title={t("markets.title")}
      actions={
        <div className="relative w-full sm:w-72">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-dim" />
          <input
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder={t("markets.filter")}
            className="h-9 w-full rounded-md border border-line bg-surface py-2 pl-9 pr-3 text-sm text-text outline-none"
          />
        </div>
      }
    >
      {isLoading ? (
        <p className="text-sm text-text-dim">{t("markets.loading")}</p>
      ) : (
        <MarketBoard markets={markets} filter={filter} />
      )}
    </PageFrame>
  );
}
