"use client";

import { useEffect, useState } from "react";
import { useRouter } from "next/navigation";
import { SearchX } from "lucide-react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { formatAtoms } from "@/lib/money";
import { marketStatusLabel } from "@/lib/labels";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import type { Market } from "@/lib/types/exchange";

export function MarketBoard({ markets, filter }: { markets: Market[]; filter?: string }) {
  const t = useT();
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
    return (
      <div className="flex flex-col items-center justify-center gap-2 rounded-lg border border-line bg-surface px-4 py-10 text-sm text-text-dim">
        <SearchX className="h-5 w-5" />
        {t("pair.none")}
      </div>
    );
  }

  return (
    <div className="overflow-x-auto rounded-lg border border-line bg-surface">
      <div className="hidden min-w-[52rem] grid-cols-[minmax(8rem,1.3fr)_repeat(4,minmax(5rem,1fr))_minmax(10rem,1.15fr)] gap-3 border-b border-line bg-surface-2/70 px-4 py-2.5 text-xs text-text-dim md:grid">
        <span>{t("markets.col.pair")}</span>
        <span className="text-right">{t("markets.col.price")}</span>
        <span className="text-right">{t("markets.col.tick")}</span>
        <span className="text-right">{t("markets.col.lot")}</span>
        <span className="text-right">{t("markets.col.min")}</span>
        <span className="text-right">{t("markets.col.status")}</span>
      </div>
      <ul>
        {rows.map((market) => {
          const quote = tokens[market.quote_ticker];
          const base = tokens[market.base_ticker];
          const price = prices[market.id];
          return (
            <li key={market.id} className="border-b border-line last:border-b-0">
              <button
                type="button"
                className="grid w-full gap-1 px-4 py-3 text-left transition-colors duration-150 hover:bg-surface-2 md:min-w-[52rem] md:grid-cols-[minmax(8rem,1.3fr)_repeat(4,minmax(5rem,1fr))_minmax(10rem,1.15fr)] md:items-center md:gap-3"
                onClick={() => router.push(`/trade/${market.id}`)}
              >
                <span className="text-sm font-medium text-text">
                  {market.id}
                  {market.investor_scope === "foreign_only" && (
                    <span className="ml-2 text-xs font-normal text-text-dim">{t("pair.foreign")}</span>
                  )}
                </span>
                <span className="num text-[13px] text-text">
                  {price ? formatAtoms(price, quote?.decimals ?? 0) : "—"}{" "}
                  <span className="text-text-dim">{market.quote_ticker}</span>
                </span>
                <Meta label={t("markets.col.tick")} value={formatAtoms(market.tick_size, quote?.decimals ?? 0)} />
                <Meta label={t("markets.col.lot")} value={formatAtoms(market.lot_size, base?.decimals ?? 0)} />
                <Meta label={t("markets.col.min")} value={formatAtoms(market.min_size, base?.decimals ?? 0)} />
                <span className="flex items-center gap-2 whitespace-nowrap text-xs text-text-dim md:justify-end">
                  <StatusChip status={market.status} label={marketStatusLabel(market.status)} />
                  <span className="num text-[13px] text-text">{market.max_slippage_bps}</span>
                  <span>bps</span>
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </div>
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

function StatusChip({ status, label }: { status: string; label: string }) {
  return (
    <span
      className={cn(
        "whitespace-nowrap rounded-md px-1.5 py-0.5 text-[11px]",
        status === "trading" && "bg-ok/15 text-ok",
        status === "halt" && "bg-danger/15 text-danger",
        status !== "trading" && status !== "halt" && "bg-surface-2 text-text-dim"
      )}
    >
      {label}
    </span>
  );
}
