"use client";

import { useEffect, useState } from "react";
import { Percent } from "lucide-react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { formatWhen } from "@/lib/money";
import { useT } from "@/lib/i18n";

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
  const t = useT();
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
    <main className="mx-auto max-w-4xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="inline-flex items-center gap-2 text-xl text-text">
        <Percent className="h-5 w-5 text-brand" />
        {t("fees.title")}
      </h1>
      {failed ? (
        <p className="mt-4 text-sm text-text">Không đọc được biểu phí.</p>
      ) : (
        <>
          <FeeTable title="Đang hiệu lực" rows={current} empty="Chưa có biểu phí hiệu lực." />
          <FeeTable title="Đã công bố, chưa tới ngày" rows={upcoming} empty="Không có biểu phí sắp hiệu lực." />
        </>
      )}
    </main>
  );
}

function pushUnique(target: Schedule[], row: Schedule, seen: Set<string>) {
  const key = row.id ?? `${row.market_id ?? "venue"}:${row.effective_at ?? ""}:${row.maker_fee_bps}:${row.taker_fee_bps}`;
  if (seen.has(key)) return;
  seen.add(key);
  target.push(row);
}

function FeeTable({ title, rows, empty }: { title: string; rows: Schedule[]; empty: string }) {
  return (
    <section className="mt-8 rounded-lg border border-line bg-surface p-4">
      <h2 className="text-sm text-text">{title}</h2>
      {rows.length === 0 ? (
        <p className="mt-2 text-sm text-text-dim">{empty}</p>
      ) : (
        <table className="mt-3 w-full text-sm">
          <thead className="text-xs text-text-dim">
            <tr>
              <th className="py-2 text-left font-normal">Cặp</th>
              <th className="py-2 text-right font-normal">Maker</th>
              <th className="py-2 text-right font-normal">Taker</th>
              <th className="py-2 text-right font-normal">VAT</th>
              <th className="py-2 text-right font-normal">Hiệu lực</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={`${row.id ?? row.market_id}-${row.effective_at}`} className="border-t border-line">
                <td className="py-2.5">{row.market_id ?? "Cả sổ"}</td>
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
