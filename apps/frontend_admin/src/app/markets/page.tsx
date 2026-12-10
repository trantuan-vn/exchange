"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { Button, EmptyRow, Note, PageHeader, Panel, StatusBadge, td, tdEnd, th, thEnd } from "@/components/ui";
import { loadStaff, opsFetch, reasonError } from "@/lib/ops";
import { shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Market = { id: string; status: string; investor_scope: string; halted_by: string | null; open_orders: number };

export default function MarketsPage() {
  const { t } = useI18n();
  const [markets, setMarkets] = useState<Market[]>([]);
  const [halted, setHalted] = useState(false);
  const [reason, setReason] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();

  useEffect(() => {
    opsFetch("/ops/markets")
      .then((response) => response.json())
      .then((body) => {
        setMarkets(body.markets ?? []);
        setHalted(Boolean(body.trading_halted));
      })
      .catch(() => setMarkets([]));
  }, []);

  async function status(market: Market, next: string) {
    const problem = reasonError(reason);
    if (problem) return setNote(t(problem));
    const response = await opsFetch("/ops/markets/status", {
      method: "POST",
      body: JSON.stringify({ market_id: market.id, status: next, reason }),
    });
    if (!response.ok) setNote(t("markets.self"));
    else setNote(t("markets.recorded"));
  }

  return (
    <Shell role="market">
      <PageHeader title={t("nav.markets")} />
      <div className="mb-4 flex items-start gap-3 rounded-lg border border-line bg-surface px-4 py-3">
        <span className={cn("mt-1.5 h-2 w-2 shrink-0 rounded-full", halted ? "bg-danger" : "bg-ok")} />
        <p className="text-sm">{halted ? t("markets.bookHalted") : t("markets.bookOpen")}</p>
      </div>
      <Panel className="mb-4 max-w-lg p-4">
        <ReasonBox value={reason} onChange={setReason} />
      </Panel>
      <Panel>
        <table className="w-full min-w-[760px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("markets.col.pair")}</th>
              <th className={th}>{t("markets.col.status")}</th>
              <th className={th}>{t("markets.col.scope")}</th>
              <th className={`${th} text-right`}>{t("markets.col.orders")}</th>
              <th className={th}>{t("markets.col.haltedBy")}</th>
              <th className={thEnd} />
            </tr>
          </thead>
          <tbody>
            {markets.length === 0 && <EmptyRow colSpan={6}>{t("markets.empty")}</EmptyRow>}
            {markets.map((market) => {
              const mine = market.halted_by === staff?.staff_id;
              return (
                <tr key={market.id} className="border-b border-line last:border-0">
                  <td className={`${td} num font-medium`}>{market.id}</td>
                  <td className={td}>
                    <StatusBadge code={market.status} empty="markets.empty" />
                  </td>
                  <td className={td}>
                    <StatusBadge code={market.investor_scope} empty="kyc.party.unknown" />
                  </td>
                  <td className={`${td} num text-right`}>{market.open_orders}</td>
                  <td className={`${td} num text-text-dim`}>{market.halted_by ? shortId(market.halted_by) : "—"}</td>
                  <td className={tdEnd}>
                    {market.status !== "halt" ? (
                      <Button type="button" variant="danger" onClick={() => status(market, "halt")}>
                        {t("markets.halt")}
                      </Button>
                    ) : (
                      <Button type="button" disabled={mine || !staff?.may_approve} onClick={() => status(market, "trading")}>
                        {mine ? t("markets.stood") : t("markets.resume")}
                      </Button>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </Panel>
      {note && (
        <div className="mt-3">
          <Note>{note}</Note>
        </div>
      )}
    </Shell>
  );
}
