"use client";

import { useEffect, useState } from "react";
import { Percent } from "lucide-react";
import { InfoPage } from "@/components/shell/InfoPage";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { infoCopy } from "@/lib/info-copy";
import { formatWhen } from "@/lib/money";
import { useUiStore } from "@/lib/ui-store";

type Schedule = {
  id: string | null;
  market_id: string | null;
  maker_fee_bps: string;
  taker_fee_bps: string;
  vat_bps: string;
  announced_at: string | null;
  effective_at: string | null;
};

export default function FeesPage() {
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).fees;
  const client = useExchangeClient();
  const markets = useExchangeStore((state) => state.markets);
  const [current, setCurrent] = useState<Schedule[]>([]);
  const [upcoming, setUpcoming] = useState<Schedule[]>([]);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    const ids = Object.keys(markets);
    void (async () => {
      try {
        const responses = await Promise.all([client.rest.getFees(), ...ids.map((id) => client.rest.getFees(id))]);
        if (cancelled) return;
        const now: Schedule[] = [];
        const later: Schedule[] = [];
        const seenNow = new Set<string>();
        const seenLater = new Set<string>();
        for (const response of responses) {
          if (response.current) pushUnique(now, response.current, seenNow);
          for (const row of response.upcoming) pushUnique(later, row, seenLater);
        }
        setCurrent(now);
        setUpcoming(later);
        setFailed(false);
      } catch {
        if (!cancelled) setFailed(true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [client, markets]);

  return (
    <InfoPage wide icon={<Percent className="h-5 w-5 text-brand" />} title={copy.title} lead={copy.lead}>
      <div className="grid gap-3 sm:grid-cols-3">
        {copy.facts.map((fact) => (
          <article key={fact.title} className="rounded-lg border border-line bg-surface p-4">
            <h2 className="text-sm text-text">{fact.title}</h2>
            <p className="mt-2 text-sm leading-6 text-text-dim">{fact.body}</p>
          </article>
        ))}
      </div>
      <p className="mt-3 text-xs text-text-dim">{copy.bps}</p>
      {failed ? (
        <p className="mt-8 text-sm text-text">{copy.failed}</p>
      ) : (
        <>
          <FeeTable title={copy.current} rows={current} empty={copy.emptyCurrent} copy={copy} />
          <FeeTable title={copy.upcoming} rows={upcoming} empty={copy.emptyUpcoming} copy={copy} />
        </>
      )}
    </InfoPage>
  );
}

function pushUnique(target: Schedule[], row: Schedule, seen: Set<string>) {
  const key = row.id ?? `${row.market_id ?? "venue"}:${row.effective_at ?? ""}:${row.maker_fee_bps}:${row.taker_fee_bps}`;
  if (seen.has(key)) return;
  seen.add(key);
  target.push(row);
}

function FeeTable({
  title,
  rows,
  empty,
  copy,
}: {
  title: string;
  rows: Schedule[];
  empty: string;
  copy: ReturnType<typeof infoCopy>["fees"];
}) {
  return (
    <section className="mt-8 rounded-lg border border-line bg-surface p-4">
      <h2 className="text-sm text-text">{title}</h2>
      {rows.length === 0 ? (
        <p className="mt-2 text-sm text-text-dim">{empty}</p>
      ) : (
        <table className="mt-3 w-full text-sm">
          <thead className="text-xs text-text-dim">
            <tr>
              <th className="py-2 text-left font-normal">{copy.cols.market}</th>
              <th className="py-2 text-right font-normal">{copy.cols.maker}</th>
              <th className="py-2 text-right font-normal">{copy.cols.taker}</th>
              <th className="py-2 text-right font-normal">{copy.cols.vat}</th>
              <th className="py-2 text-right font-normal">{copy.cols.effective}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={`${row.id ?? row.market_id}-${row.effective_at}`} className="border-t border-line">
                <td className="py-2.5">{row.market_id ?? copy.allMarkets}</td>
                <td className="num py-2.5 text-[13px]">
                  {row.maker_fee_bps} <span className="text-text-dim">bps</span>
                </td>
                <td className="num py-2.5 text-[13px]">
                  {row.taker_fee_bps} <span className="text-text-dim">bps</span>
                </td>
                <td className="num py-2.5 text-[13px]">
                  {row.vat_bps} <span className="text-text-dim">bps</span>
                </td>
                <td className="num py-2.5 text-[13px]">{formatWhen(row.effective_at) ?? "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
