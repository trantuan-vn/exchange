"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { formatAtoms } from "@/lib/money";
import { marketStatusLabel } from "@/lib/labels";
import type { Market } from "@/lib/types/exchange";

export function MarketBoard({ markets, filter }: { markets: Market[]; filter?: string }) {
  const router = useRouter();
  const client = useExchangeClient();
  const tokens = useExchangeStore((state) => state.tokens);
  const [prices, setPrices] = useState<Record<string, string>>({});
  const needle = filter?.trim().toLowerCase() ?? "";
  const rows = markets.filter((market) => !needle || market.id.toLowerCase().includes(needle));

  useEffect(() => {
    let cancelled = false;
    const now = Math.floor(Date.now() / 1000);
    void (async () => {
      const entries = await Promise.all(
        markets.map(async (market) => {
          try {
            const candles = await client.rest.getCandles({
              marketId: market.id,
              interval: "1m",
              from: now - 60 * 60 * 24 * 7,
              to: now,
              countBack: 1,
            });
            const close = candles.at(-1)?.close;
            return [market.id, close === undefined ? "" : String(Math.round(close))] as const;
          } catch {
            return [market.id, ""] as const;
          }
        })
      );
      if (!cancelled) setPrices(Object.fromEntries(entries));
    })();
    return () => {
      cancelled = true;
    };
  }, [client, markets]);

  if (rows.length === 0) {
    return <p className="text-sm text-text-dim">Không có cặp này</p>;
  }

  return (
    <ul className="overflow-hidden rounded-lg border border-line">
      {rows.map((market) => {
        const quote = tokens[market.quote_ticker];
        const base = tokens[market.base_ticker];
        const price = prices[market.id];
        return (
          <li key={market.id} className="border-b border-line last:border-b-0">
            <button
              type="button"
              className="grid w-full gap-1 px-3 py-2 text-left hover:bg-surface-2 md:grid-cols-[1.2fr_1fr_1fr_1fr_1fr_1fr] md:items-center"
              onClick={() => router.push(`/trade/${market.id}`)}
            >
              <span className="text-sm text-text">
                {market.id}
                {market.investor_scope === "foreign_only" && (
                  <span className="ml-2 text-xs text-text-dim">Nhà đầu tư nước ngoài</span>
                )}
              </span>
              <span className="num text-[13px] text-text">
                {price ? formatAtoms(price, quote?.decimals ?? 0) : "—"}{" "}
                <span className="text-text-dim">{market.quote_ticker}</span>
              </span>
              <Meta label="Bước giá" value={formatAtoms(market.tick_size, quote?.decimals ?? 0)} />
              <Meta label="Lô" value={formatAtoms(market.lot_size, base?.decimals ?? 0)} />
              <Meta label="Tối thiểu" value={formatAtoms(market.min_size, base?.decimals ?? 0)} />
              <span className="text-xs text-text-dim md:text-right">
                {marketStatusLabel(market.status)}
                <span className="num ml-2 text-[13px] text-text">{market.max_slippage_bps}</span>
                <span className="ml-1">bps trần</span>
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function Meta({ label, value }: { label: string; value: string }) {
  return (
    <span className="flex justify-between gap-3 text-xs md:block md:text-right">
      <span className="text-text-dim md:hidden">{label}</span>
      <span className="num text-[13px] text-text">{value}</span>
    </span>
  );
}
