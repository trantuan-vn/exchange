"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { Button, EmptyRow, PageHeader, Panel, StatusBadge, td, tdEnd, th, thEnd } from "@/components/ui";
import { loadStaff, opsFetch } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";

type Row = { id: string; code: string; subject: string; body: string; state: string };

export default function ComplaintsPage() {
  const { t } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const staff = typeof window === "undefined" ? null : loadStaff();
  useEffect(() => {
    opsFetch("/ops/complaints")
      .then((response) => response.json())
      .then((body) => setRows(body.complaints ?? []))
      .catch(() => setRows([]));
  }, []);
  return (
    <Shell role="support">
      <PageHeader title={t("nav.complaints")} />
      <Panel>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("complaints.col.code")}</th>
              <th className={th}>{t("complaints.col.state")}</th>
              <th className={th}>{t("complaints.col.subject")}</th>
              <th className={thEnd} />
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={4}>{t("complaints.empty")}</EmptyRow>}
            {rows.map((row) => {
              const named = staff ? row.subject.includes(staff.display_name) || row.body.includes(staff.display_name) : false;
              return (
                <tr key={row.id} className="border-b border-line last:border-0">
                  <td className={`${td} num`}>{row.code}</td>
                  <td className={td}>
                    <StatusBadge code={row.state} empty="kyc.party.unknown" />
                  </td>
                  <td className={td}>{row.subject}</td>
                  <td className={tdEnd}>
                    <Button
                      type="button"
                      disabled={named}
                      onClick={() => opsFetch("/ops/complaints/assign", { method: "POST", body: JSON.stringify({ id: row.id }) })}
                    >
                      {t("complaints.take")}
                    </Button>
                    {named && <p className="mt-1 text-xs text-warn">{t("complaints.named")}</p>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </Panel>
    </Shell>
  );
}
