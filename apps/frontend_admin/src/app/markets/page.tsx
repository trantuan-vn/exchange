"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { loadStaff, opsFetch, reasonError } from "@/lib/ops";

type Market = { id: string; status: string; investor_scope: string; halted_by: string | null; open_orders: number };

export default function MarketsPage() {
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
    if (problem) return setNote(problem);
    const response = await opsFetch("/ops/markets/status", {
      method: "POST",
      body: JSON.stringify({ market_id: market.id, status: next, reason }),
    });
    if (!response.ok) setNote("Không được duyệt cả hai chỗ.");
    else setNote("Đã ghi. Lệnh mở giữ nguyên. Khách không đặt thêm được.");
  }

  return (
    <Shell role="market">
      <h1 className="mb-2 text-xl">Thị trường</h1>
      <p className="mb-4 text-sm text-text-dim">
        Sổ {halted ? "đang ngắt" : "đang mở"}. Mở cờ sổ không đưa từng thị trường về giao dịch.
      </p>
      <ReasonBox value={reason} onChange={setReason} />
      <ul className="mt-4 space-y-3">
        {markets.map((market) => {
          const mine = market.halted_by === staff?.staff_id;
          return (
            <li key={market.id} className="rounded-md border border-line p-3 text-sm">
              <p>
                {market.id} · {market.status} · {market.investor_scope} · lệnh mở {market.open_orders}
              </p>
              {market.status !== "halt" ? (
                <button type="button" className="mt-2 rounded-md border border-danger px-3 py-1" onClick={() => status(market, "halt")}>
                  Ngắt
                </button>
              ) : (
                <button type="button" disabled={mine || !staff?.may_approve} className="mt-2 rounded-md border border-line px-3 py-1" onClick={() => status(market, "trading")}>
                  {mine ? "Bạn đã đứng chỗ thứ nhất." : "Mở lại giao dịch"}
                </button>
              )}
            </li>
          );
        })}
      </ul>
      {note && <p className="mt-3 text-sm">{note}</p>}
    </Shell>
  );
}
