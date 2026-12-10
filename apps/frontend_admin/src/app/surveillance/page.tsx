"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { Badge, Button, EmptyRow, PageHeader, Panel, td, th } from "@/components/ui";
import { opsFetch, reasonError } from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Alert = { id: string; rule: string; created_at: string; closed: boolean };

export default function SurveillancePage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Alert[]>([]);
  const [note, setNote] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    opsFetch("/ops/surveillance")
      .then((response) => response.json())
      .then((body) => setRows(body.alerts ?? []))
      .catch(() => setRows([]));
  }, []);
  const open = rows.find((row) => !row.closed);
  return (
    <Shell role="compliance">
      <PageHeader title={t("nav.alerts")} hint={t("alerts.hint")} />
      <Panel>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("alerts.col.id")}</th>
              <th className={th}>{t("alerts.col.rule")}</th>
              <th className={th}>{t("alerts.col.time")}</th>
              <th className={th}>{t("alerts.col.state")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={4}>{t("alerts.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr key={row.id} className="border-b border-line last:border-0">
                <td className={`${td} num`}>{shortId(row.id)}</td>
                <td className={`${td} num`}>{row.rule}</td>
                <td className={`${td} num text-text-dim`}>{formatWhen(row.created_at, locale)}</td>
                <td className={td}>
                  <Badge tone={row.closed ? "neutral" : "warn"}>{row.closed ? t("alerts.closed") : t("alerts.open")}</Badge>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <Panel className="mt-4 max-w-lg p-4">
        <ReasonBox value={note} onChange={setNote} />
        <Button
          type="button"
          className="mt-3"
          disabled={!open}
          onClick={async () => {
            const problem = reasonError(note);
            if (problem) return setMessage(t(problem));
            if (!open) return;
            await opsFetch("/ops/surveillance/disposition", {
              method: "POST",
              body: JSON.stringify({ alert_id: open.id, outcome: "not_suspicious", note }),
            });
            setMessage(t("alerts.recorded"));
          }}
        >
          {t("alerts.close")}
        </Button>
        {message && <p className="mt-2 text-sm">{message}</p>}
      </Panel>
    </Shell>
  );
}
