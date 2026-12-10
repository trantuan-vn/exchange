"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { loadStaff, opsFetch } from "@/lib/ops";

type Row = { id: string; code: string; subject: string; body: string; state: string };

export default function ComplaintsPage() {
  const [rows, setRows] = useState<Row[]>([]);
  const staff = typeof window === "undefined" ? null : loadStaff();
  useEffect(() => {
    opsFetch("/ops/complaints").then((response) => response.json()).then((body) => setRows(body.complaints ?? [])).catch(() => setRows([]));
  }, []);
  return (
    <Shell role="support">
      <h1 className="mb-4 text-xl">Khiếu nại</h1>
      <ul className="space-y-3 text-sm">
        {rows.map((row) => {
          const named = staff ? row.subject.includes(staff.display_name) || row.body.includes(staff.display_name) : false;
          return (
            <li key={row.id} className="border-b border-line pb-2">
              <p>
                {row.code} · {row.state}
              </p>
              <p>{row.subject}</p>
              <button
                type="button"
                disabled={named}
                className="mt-1 rounded-md border border-line px-2 py-1"
                onClick={() => opsFetch("/ops/complaints/assign", { method: "POST", body: JSON.stringify({ id: row.id }) })}
              >
                Nhận
              </button>
              {named && <p className="text-warn">Tên của bạn nằm trong vụ này.</p>}
            </li>
          );
        })}
      </ul>
    </Shell>
  );
}
