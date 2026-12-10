"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { EmptyRow, PageHeader, Panel, td, th } from "@/components/ui";
import { opsFetch } from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

export default function EngineeringPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Array<{ action: string; at: string }>>([]);
  useEffect(() => {
    opsFetch("/ops/engineering")
      .then((response) => response.json())
      .then((body) => setRows(body.events ?? []))
      .catch(() => setRows([]));
  }, []);
  return (
    <Shell role="engineering">
      <PageHeader title={t("nav.engineering")} />
      <Panel>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("eng.col.action")}</th>
              <th className={th}>{t("eng.col.time")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={2}>{t("eng.empty")}</EmptyRow>}
            {rows.map((row, index) => (
              <tr key={index} className="border-b border-line last:border-0">
                <td className={`${td} num`}>{row.action}</td>
                <td className={`${td} num text-text-dim`}>{formatWhen(row.at, locale)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
    </Shell>
  );
}
