"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { EmptyRow, PageHeader, Panel, td, th } from "@/components/ui";
import { opsFetch } from "@/lib/ops";
import { useI18n, type Key } from "@/lib/i18n";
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

type BookStats = {
  window: string;
  fills: number;
  buys: number;
  sells: number;
  quote_volume: string;
  fees: string;
  vat: string;
  tax: string;
  open_orders: number;
  alerts_open?: number;
  complaints_open?: number;
  markets: MarketStat[];
};

const WINDOWS: { id: string; label: Key }[] = [
  { id: "24h", label: "stats.24h" },
  { id: "7d", label: "stats.7d" },
  { id: "30d", label: "stats.30d" },
  { id: "all", label: "stats.all" },
];

const ROLES = ["market", "legal", "compliance", "reconciliation", "support"];

function amount(value: string | number, locale: string): string {
  try {
    return new Intl.NumberFormat(locale === "vi" ? "vi-VN" : "en-US").format(BigInt(value));
  } catch {
    return String(value);
  }
}

export default function StatisticsPage() {
  const { t, locale } = useI18n();
  const [windowId, setWindowId] = useState("30d");
  const [stats, setStats] = useState<BookStats | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setFailed(false);
    opsFetch(`/ops/stats?window=${windowId}`)
      .then(async (response) => {
        if (!response.ok) throw new Error("stats");
        const body = (await response.json()) as BookStats;
        if (!cancelled) setStats(body);
      })
      .catch(() => {
        if (!cancelled) {
          setStats(null);
          setFailed(true);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [windowId]);

  const cards: { label: Key; value: string }[] = stats
    ? [
        { label: "stats.fills", value: amount(stats.fills, locale) },
        { label: "stats.buys", value: amount(stats.buys, locale) },
        { label: "stats.sells", value: amount(stats.sells, locale) },
        { label: "stats.volume", value: amount(stats.quote_volume, locale) },
        { label: "stats.fees", value: amount(stats.fees, locale) },
        { label: "stats.vat", value: amount(stats.vat, locale) },
        { label: "stats.tax", value: amount(stats.tax, locale) },
        { label: "stats.openOrders", value: amount(stats.open_orders, locale) },
        ...(stats.alerts_open == null
          ? []
          : [{ label: "stats.alerts" as Key, value: amount(stats.alerts_open, locale) }]),
        ...(stats.complaints_open == null
          ? []
          : [{ label: "stats.complaints" as Key, value: amount(stats.complaints_open, locale) }]),
      ]
    : [];

  return (
    <Shell roles={ROLES}>
      <PageHeader title={t("nav.statistics")} hint={t("stats.lead")} />
      <div className="mb-4 flex flex-wrap gap-1">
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
      {failed && <p className="text-sm">{t("stats.failed")}</p>}
      {stats && (
        <div className="space-y-4">
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            {cards.map((card) => (
              <article key={card.label} className="rounded-lg border border-line bg-surface px-3 py-3">
                <p className="text-xs text-text-dim">{t(card.label)}</p>
                <p className="num mt-1 text-right text-sm">{card.value}</p>
              </article>
            ))}
          </div>
          <Panel>
            <h2 className="border-b border-line px-3 py-2 text-sm">{t("stats.markets")}</h2>
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("stats.col.market")}</th>
                  <th className={`${th} text-right`}>{t("stats.fills")}</th>
                  <th className={`${th} text-right`}>{t("stats.buys")}</th>
                  <th className={`${th} text-right`}>{t("stats.sells")}</th>
                  <th className={`${th} text-right`}>{t("stats.volume")}</th>
                  <th className={`${th} text-right`}>{t("stats.fees")}</th>
                  <th className={`${th} text-right`}>{t("stats.tax")}</th>
                </tr>
              </thead>
              <tbody>
                {stats.markets.length === 0 && <EmptyRow colSpan={7}>{t("stats.empty")}</EmptyRow>}
                {stats.markets.map((row) => (
                  <tr key={row.market_id} className="border-b border-line last:border-0">
                    <td className={`${td} num`}>{row.market_id}</td>
                    <td className={`${td} num text-right`}>{amount(row.fills, locale)}</td>
                    <td className={`${td} num text-right text-up`}>{amount(row.buys, locale)}</td>
                    <td className={`${td} num text-right text-down`}>{amount(row.sells, locale)}</td>
                    <td className={`${td} num text-right`}>{amount(row.quote_volume, locale)}</td>
                    <td className={`${td} num text-right`}>{amount(row.fees, locale)}</td>
                    <td className={`${td} num text-right`}>{amount(row.tax, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Panel>
        </div>
      )}
    </Shell>
  );
}
