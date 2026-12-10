"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { opsFetch } from "@/lib/ops";

export default function PublicationsPage() {
  const [procedures, setProcedures] = useState<Array<{ code: string; status: string }>>([]);
  const [incidents, setIncidents] = useState<Array<{ id: string; customer_impact: boolean; opened_at: string }>>([]);
  useEffect(() => {
    opsFetch("/ops/procedures").then((response) => response.json()).then((body) => setProcedures(body.procedures ?? [])).catch(() => setProcedures([]));
    opsFetch("/ops/incidents").then((response) => response.json()).then((body) => setIncidents(body.incidents ?? [])).catch(() => setIncidents([]));
  }, []);
  const due = incidents.find((row) => row.customer_impact);
  const late = due ? Date.now() - new Date(due.opened_at).getTime() > 24 * 3600 * 1000 : false;
  return (
    <Shell role="legal">
      <h1 className="mb-4 text-xl">Quy trình và công bố</h1>
      {due && <p className={late ? "text-danger" : "text-warn"}>{late ? "Đã quá hạn công bố." : "Sự cố có tác động tới khách đang trong hạn 24 giờ."}</p>}
      <ul className="mt-4 space-y-1 text-sm">
        {procedures.map((row) => (
          <li key={row.code}>
            {row.code} · {row.status}
          </li>
        ))}
      </ul>
    </Shell>
  );
}
