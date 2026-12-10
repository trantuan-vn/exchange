"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { EmptyRow, Note, PageHeader, Panel, StatusBadge, td, th } from "@/components/ui";
import { opsFetch } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";

export default function PublicationsPage() {
  const { t } = useI18n();
  const [procedures, setProcedures] = useState<Array<{ code: string; status: string }>>([]);
  const [incidents, setIncidents] = useState<Array<{ id: string; customer_impact: boolean; opened_at: string }>>([]);
  useEffect(() => {
    opsFetch("/ops/procedures")
      .then((response) => response.json())
      .then((body) => setProcedures(body.procedures ?? []))
      .catch(() => setProcedures([]));
    opsFetch("/ops/incidents")
      .then((response) => response.json())
      .then((body) => setIncidents(body.incidents ?? []))
      .catch(() => setIncidents([]));
  }, []);
  const due = incidents.find((row) => row.customer_impact);
  const late = due ? Date.now() - new Date(due.opened_at).getTime() > 24 * 3600 * 1000 : false;
  return (
    <Shell role="legal">
      <PageHeader title={t("nav.publications")} />
      {due && <Note tone={late ? "danger" : "warn"}>{late ? t("pub.late") : t("pub.due")}</Note>}
      <Panel className={due ? "mt-4" : undefined}>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("pub.col.code")}</th>
              <th className={th}>{t("pub.col.status")}</th>
            </tr>
          </thead>
          <tbody>
            {procedures.length === 0 && <EmptyRow colSpan={2}>{t("pub.empty")}</EmptyRow>}
            {procedures.map((row) => (
              <tr key={row.code} className="border-b border-line last:border-0">
                <td className={`${td} num`}>{row.code}</td>
                <td className={td}>
                  <StatusBadge code={row.status} empty="kyc.party.unknown" />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
    </Shell>
  );
}
