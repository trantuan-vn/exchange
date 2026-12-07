"use client";

import { useState } from "react";
import { useMarkets } from "@/lib/hooks";
import { MarketBoard } from "@/components/markets/MarketBoard";

export default function MarketsPage() {
  const { markets, isLoading } = useMarkets();
  const [filter, setFilter] = useState("");

  return (
    <main className="mx-auto max-w-5xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="text-xl text-text">Thị trường</h1>
      <input
        value={filter}
        onChange={(event) => setFilter(event.target.value)}
        placeholder="Lọc cặp"
        className="mt-4 h-9 w-full max-w-xs rounded-md border border-line bg-surface-2 px-3 text-sm text-text outline-none"
      />
      <div className="mt-4">
        {isLoading ? (
          <p className="text-sm text-text-dim">Đang tải cặp.</p>
        ) : (
          <MarketBoard markets={markets} filter={filter} />
        )}
      </div>
    </main>
  );
}
