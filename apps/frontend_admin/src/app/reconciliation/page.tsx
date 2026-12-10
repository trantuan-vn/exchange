"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { loadStaff, opsFetch } from "@/lib/ops";

type Row = { token: string; chain_or_bank: string; book: string; gap: string; clean: boolean; at: string; withdrawals_enabled: boolean | null };
type Sweep = { id: string; kind: string; amount: string; status: string; reference: string };

export default function ReconciliationPage() {
  const [rows, setRows] = useState<Row[]>([]);
  const [sweeps, setSweeps] = useState<Sweep[]>([]);
  const staff = typeof window === "undefined" ? null : loadStaff();
  useEffect(() => {
    opsFetch("/ops/reconciliation").then((response) => response.json()).then((body) => setRows(body.rows ?? [])).catch(() => setRows([]));
    opsFetch("/ops/sweeps").then((response) => response.json()).then((body) => setSweeps(body.sweeps ?? [])).catch(() => setSweeps([]));
  }, []);
  return (
    <Shell role="reconciliation">
      <h1 className="mb-4 text-xl">Đối soát</h1>
      <ul className="space-y-2 text-sm">
        {rows.map((row) => (
          <li key={row.token} className={row.clean ? "border-b border-line py-2" : "border-b border-danger py-2"}>
            {row.token}: sổ {row.book}, ngoài {row.chain_or_bank}, chênh {row.gap}, {row.clean ? "sạch" : "lệch"}, rút {row.withdrawals_enabled ? "mở" : "ngắt"}
          </li>
        ))}
      </ul>
      <h2 className="mt-6 text-lg">Quét phí và thuế</h2>
      <p className="text-sm text-text-dim">Hai người đối soát. Số quét không lớn hơn phần đã thu.</p>
      <ul className="mt-2 space-y-2 text-sm">
        {sweeps.map((row) => (
          <li key={row.id}>
            {row.kind} {row.amount} · {row.status} · {row.reference}
          </li>
        ))}
      </ul>
      {!staff?.may_approve && <p className="mt-3 text-sm text-warn">Chưa được duyệt trong 24 giờ đầu.</p>}
    </Shell>
  );
}
