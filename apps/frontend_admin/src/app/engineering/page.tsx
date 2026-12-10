"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { opsFetch } from "@/lib/ops";

export default function EngineeringPage() {
  const [rows, setRows] = useState<Array<{ action: string; at: string }>>([]);
  useEffect(() => {
    opsFetch("/ops/engineering").then((response) => response.json()).then((body) => setRows(body.events ?? [])).catch(() => setRows([]));
  }, []);
  return (
    <Shell role="engineering">
      <h1 className="mb-4 text-xl">Kỹ thuật</h1>
      <ul className="space-y-1 text-sm">
        {rows.map((row, index) => (
          <li key={index}>
            {row.action} · {row.at}
          </li>
        ))}
      </ul>
    </Shell>
  );
}
