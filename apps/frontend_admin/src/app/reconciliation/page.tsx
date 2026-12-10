"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { Badge, EmptyRow, PageHeader, Panel, td, th } from "@/components/ui";
import { loadStaff, opsFetch } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Row = { token: string; chain_or_bank: string; book: string; gap: string; clean: boolean; at: string; withdrawals_enabled: boolean | null };
type Sweep = { id: string; kind: string; amount: string; status: string; reference: string };

export default function ReconciliationPage() {
  const { t } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const [sweeps, setSweeps] = useState<Sweep[]>([]);
  const staff = typeof window === "undefined" ? null : loadStaff();
  useEffect(() => {
    opsFetch("/ops/reconciliation")
      .then((response) => response.json())
      .then((body) => setRows(body.rows ?? []))
      .catch(() => setRows([]));
    opsFetch("/ops/sweeps")
      .then((response) => response.json())
      .then((body) => setSweeps(body.sweeps ?? []))
      .catch(() => setSweeps([]));
  }, []);
  return (
    <Shell role="reconciliation">
      <PageHeader title={t("nav.recon")} />
      <Panel>
        <table className="w-full min-w-[640px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("recon.col.token")}</th>
              <th className={`${th} text-right`}>{t("recon.col.book")}</th>
              <th className={`${th} text-right`}>{t("recon.col.external")}</th>
              <th className={`${th} text-right`}>{t("recon.col.gap")}</th>
              <th className={th}>{t("recon.col.state")}</th>
              <th className={th}>{t("recon.col.withdrawals")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={6}>{t("recon.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr key={row.token} className={cn("border-b border-line last:border-0", !row.clean && "bg-danger/10")}>
                <td className={`${td} font-medium`}>{row.token}</td>
                <td className={`${td} num text-right`}>{row.book}</td>
                <td className={`${td} num text-right`}>{row.chain_or_bank}</td>
                <td className={cn(td, "num text-right", !row.clean && "text-danger")}>{row.gap}</td>
                <td className={td}>
                  <Badge tone={row.clean ? "ok" : "danger"}>{row.clean ? t("recon.clean") : t("recon.gap")}</Badge>
                </td>
                <td className={td}>
                  <Badge tone={row.withdrawals_enabled ? "ok" : "danger"}>{row.withdrawals_enabled ? t("recon.on") : t("recon.off")}</Badge>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <h2 className="mb-1 mt-6 text-lg font-medium tracking-tight">{t("recon.sweeps")}</h2>
      <p className="mb-3 text-sm text-text-dim">{t("recon.sweepsHint")}</p>
      <Panel>
        <table className="w-full min-w-[640px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("recon.col.kind")}</th>
              <th className={`${th} text-right`}>{t("recon.col.amount")}</th>
              <th className={th}>{t("recon.col.status")}</th>
              <th className={th}>{t("recon.col.ref")}</th>
            </tr>
          </thead>
          <tbody>
            {sweeps.length === 0 && <EmptyRow colSpan={4}>{t("recon.sweepsEmpty")}</EmptyRow>}
            {sweeps.map((row) => (
              <tr key={row.id} className="border-b border-line last:border-0">
                <td className={td}>{row.kind}</td>
                <td className={`${td} num text-right`}>{row.amount}</td>
                <td className={td}>{row.status}</td>
                <td className={`${td} num text-text-dim`}>{row.reference}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      {!staff?.may_approve && <p className="mt-3 text-sm text-warn">{t("header.cooloff")}</p>}
    </Shell>
  );
}
