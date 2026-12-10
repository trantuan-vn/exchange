"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { opsFetch, reasonError } from "@/lib/ops";

type Alert = { id: string; rule: string; created_at: string; closed: boolean };

export default function SurveillancePage() {
  const [rows, setRows] = useState<Alert[]>([]);
  const [note, setNote] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    opsFetch("/ops/surveillance").then((response) => response.json()).then((body) => setRows(body.alerts ?? [])).catch(() => setRows([]));
  }, []);
  return (
    <Shell role="compliance">
      <h1 className="mb-4 text-xl">Cảnh báo</h1>
      <p className="mb-3 text-sm text-text-dim">Bán để đóng phần đang có vẫn được. Mua và rút không được.</p>
      <ul className="space-y-2 text-sm">
        {rows.map((row) => (
          <li key={row.id}>
            {row.id.slice(0, 8)} · {row.rule} · {row.created_at} · {row.closed ? "đã đóng" : "đang mở"}
          </li>
        ))}
      </ul>
      <div className="mt-4 max-w-lg">
        <ReasonBox value={note} onChange={setNote} />
        <button
          type="button"
          className="mt-2 rounded-md border border-line px-3 py-2"
          onClick={async () => {
            const problem = reasonError(note);
            if (problem) return setMessage(problem);
            const open = rows.find((row) => !row.closed);
            if (!open) return;
            await opsFetch("/ops/surveillance/disposition", {
              method: "POST",
              body: JSON.stringify({ alert_id: open.id, outcome: "not_suspicious", note }),
            });
            setMessage("Đã ghi một dòng mới.");
          }}
        >
          Đóng cảnh báo
        </button>
        {message && <p className="mt-2 text-sm">{message}</p>}
      </div>
    </Shell>
  );
}
