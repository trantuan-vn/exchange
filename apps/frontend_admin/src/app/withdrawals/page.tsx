"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { loadStaff, opsFetch } from "@/lib/ops";

type Row = { id: string; token: string; amount: string; destination: string; status: string; created_at: string };

export default function WithdrawalsPage() {
  const [rows, setRows] = useState<Row[]>([]);
  const staff = typeof window === "undefined" ? null : loadStaff();
  useEffect(() => {
    opsFetch("/ops/withdrawals").then((response) => response.json()).then((body) => setRows(body.withdrawals ?? [])).catch(() => setRows([]));
  }, []);
  return (
    <Shell role="withdrawals">
      <h1 className="mb-4 text-xl">Hàng rút</h1>
      <ul className="space-y-2 text-sm">
        {rows.map((row) => (
          <li key={row.id} className="border-b border-line py-2">
            <p>
              {row.id.slice(0, 8)} · {row.token} · {row.amount} · {row.destination.slice(0, 8)} · {row.status}
            </p>
            <p className="text-text-dim">{row.created_at}</p>
            <button
              type="button"
              disabled={!staff?.may_approve}
              className="mt-1 rounded-md border border-line px-2 py-1"
              onClick={() => opsFetch("/ops/withdrawals/approve", { method: "POST", body: JSON.stringify({ id: row.id }) })}
            >
              Duyệt
            </button>
          </li>
        ))}
      </ul>
    </Shell>
  );
}
