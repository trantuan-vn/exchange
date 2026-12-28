"use client";

import { useCallback, useEffect, useState } from "react";
import { BarChart3 } from "lucide-react";
import { PageFrame } from "@/components/shell/PageFrame";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { SessionApiError, sessionJson } from "@/lib/bots";
import { translate, useT, type I18nKey } from "@/lib/i18n";
import { useUiStore } from "@/lib/ui-store";
import { cn } from "@/lib/utils";

type MarketStat = {
  market_id: string;
  fills: number;
  buys: number;
  sells: number;
  quote_volume: string;
  fees: string;
  vat: string;
  tax: string;
};

type AccountStats = {
  window: string;
  fills: number;
  buys: number;
  sells: number;
  quote_volume: string;
  fees: string;
  vat: string;
  tax: string;
  open_orders: number;
  markets: MarketStat[];
};

const WINDOWS: { id: string; label: I18nKey }[] = [
  { id: "24h", label: "stats.24h" },
  { id: "7d", label: "stats.7d" },
  { id: "30d", label: "stats.30d" },
  { id: "all", label: "stats.all" },
];

function formatAmount(value: string | number | null | undefined, locale: string): string {
  if (value == null || value === "") return "—";
  try {
    return new Intl.NumberFormat(locale === "vi" ? "vi-VN" : "en-US").format(BigInt(value));
  } catch {
    return String(value);
  }
}

export default function StatsPage() {
  const t = useT();
  const locale = useUiStore((state) => state.locale);
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const [windowId, setWindowId] = useState("30d");
  const [stats, setStats] = useState<AccountStats | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    const next = await sessionJson<AccountStats>(`/api/stats?window=${windowId}`, client.rest.getSessionToken());
    setStats(next.body);
    setError(null);
  }, [client, windowId]);

  useEffect(() => {
    if (!isAuthenticated) return;
    let cancelled = false;
    void load().catch((err: unknown) => {
      if (cancelled) return;
      const code = err instanceof SessionApiError ? err.code : undefined;
      const sentence = translate(useUiStore.getState().locale, "stats.failed");
      setStats(null);
      setError(code ? `${sentence} ${code}` : sentence);
    });
    return () => {
      cancelled = true;
    };
  }, [isAuthenticated, load]);

  const cards: { label: I18nKey; value: string }[] = stats
    ? [
        { label: "stats.fills", value: formatAmount(stats.fills, locale) },
        { label: "stats.buys", value: formatAmount(stats.buys, locale) },
        { label: "stats.sells", value: formatAmount(stats.sells, locale) },
        { label: "stats.volume", value: formatAmount(stats.quote_volume, locale) },
        { label: "stats.fees", value: formatAmount(stats.fees, locale) },
        { label: "stats.vat", value: formatAmount(stats.vat, locale) },
        { label: "stats.tax", value: formatAmount(stats.tax, locale) },
        { label: "stats.openOrders", value: formatAmount(stats.open_orders, locale) },
      ]
    : [];

  return (
    <PageFrame
      icon={<BarChart3 />}
      title={t("nav.stats")}
      lead={t("stats.lead")}
      actions={
        <div className="flex flex-wrap gap-1">
          {WINDOWS.map((item) => (
            <button
              key={item.id}
              type="button"
              className={cn(
                "h-8 rounded-md px-2.5 text-sm transition-colors duration-150",
                windowId === item.id ? "bg-surface-2 text-text" : "text-text-dim hover:text-text"
              )}
              onClick={() => setWindowId(item.id)}
            >
              {t(item.label)}
            </button>
          ))}
        </div>
      }
    >
      {!isAuthenticated ? (
        <p className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">{t("stats.login")}</p>
      ) : error ? (
        <p className="text-sm text-text">{error}</p>
      ) : (
        <div className="space-y-4">
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            {cards.map((card) => (
              <article key={card.label} className="rounded-lg border border-line bg-surface px-4 py-3">
                <p className="text-xs text-text-dim">{t(card.label)}</p>
                <p className="mt-1 text-right font-mono text-sm tabular-nums text-text">{card.value}</p>
              </article>
            ))}
          </div>
          <section className="overflow-x-auto rounded-lg border border-line bg-surface">
            <h2 className="border-b border-line px-4 py-3 text-sm text-text">{t("stats.markets")}</h2>
            <table className="w-full min-w-[40rem] text-sm">
              <thead>
                <tr className="border-b border-line text-xs text-text-dim">
                  <th className="px-4 py-2 text-left font-normal">{t("stats.col.market")}</th>
                  <th className="px-3 py-2 text-right font-normal">{t("stats.fills")}</th>
                  <th className="px-3 py-2 text-right font-normal">{t("stats.buys")}</th>
                  <th className="px-3 py-2 text-right font-normal">{t("stats.sells")}</th>
                  <th className="px-3 py-2 text-right font-normal">{t("stats.volume")}</th>
                  <th className="px-3 py-2 text-right font-normal">{t("stats.fees")}</th>
                  <th className="px-4 py-2 text-right font-normal">{t("stats.tax")}</th>
                </tr>
              </thead>
              <tbody>
                {stats && stats.markets.length === 0 && (
                  <tr>
                    <td colSpan={7} className="px-4 py-8 text-center text-sm text-text-dim">
                      {t("stats.empty")}
                    </td>
                  </tr>
                )}
                {stats?.markets.map((row) => (
                  <tr key={row.market_id} className="border-b border-line last:border-0">
                    <td className="px-4 py-2 font-mono text-xs">{row.market_id}</td>
                    <td className="px-3 py-2 text-right font-mono text-xs tabular-nums">
                      {formatAmount(row.fills, locale)}
                    </td>
                    <td className="px-3 py-2 text-right font-mono text-xs tabular-nums text-up">
                      {formatAmount(row.buys, locale)}
                    </td>
                    <td className="px-3 py-2 text-right font-mono text-xs tabular-nums text-down">
                      {formatAmount(row.sells, locale)}
                    </td>
                    <td className="px-3 py-2 text-right font-mono text-xs tabular-nums">
                      {formatAmount(row.quote_volume, locale)}
                    </td>
                    <td className="px-3 py-2 text-right font-mono text-xs tabular-nums">
                      {formatAmount(row.fees, locale)}
                    </td>
                    <td className="px-4 py-2 text-right font-mono text-xs tabular-nums">
                      {formatAmount(row.tax, locale)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        </div>
      )}
    </PageFrame>
  );
}
