"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { opsFetch } from "@/lib/ops";

type Row = { id: string; display_name: string; roles: string[] };

export default function StaffPage() {
  const [rows, setRows] = useState<Row[]>([]);
  useEffect(() => {
    opsFetch("/ops/staff").then((response) => response.json()).then((body) => setRows(body.staff ?? [])).catch(() => setRows([]));
  }, []);
  return (
    <Shell role="legal">
      <h1 className="mb-4 text-xl">Nhân sự</h1>
      <p className="mb-3 text-sm text-text-dim">Cấp vai trò cần hai người pháp chế. Người được cấp không phải một trong hai.</p>
      <ul className="space-y-2 text-sm">
        {rows.map((row) => (
          <li key={row.id}>
            {row.display_name}: {row.roles.join(", ") || "chưa có vai trò"}
          </li>
        ))}
      </ul>
    </Shell>
  );
}
