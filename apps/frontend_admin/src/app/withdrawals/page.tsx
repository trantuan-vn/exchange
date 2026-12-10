"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { Button, EmptyRow, PageHeader, Panel, StatusBadge, td, tdEnd, th, thEnd } from "@/components/ui";
import { loadStaff, opsFetch } from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Row = { id: string; token: string; amount: string; destination: string; status: string; created_at: string };

export default function WithdrawalsPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const staff = typeof window === "undefined" ? null : loadStaff();
  useEffect(() => {
    opsFetch("/ops/withdrawals")
      .then((response) => response.json())
      .then((body) => setRows(body.withdrawals ?? []))
      .catch(() => setRows([]));
  }, []);
  return (
    <Shell role="withdrawals">
      <PageHeader title={t("nav.withdrawals")} />
      <Panel>
        <table className="w-full min-w-[760px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("wd.col.id")}</th>
              <th className={th}>{t("wd.col.token")}</th>
              <th className={`${th} text-right`}>{t("wd.col.amount")}</th>
              <th className={th}>{t("wd.col.dest")}</th>
              <th className={th}>{t("wd.col.status")}</th>
              <th className={th}>{t("wd.col.time")}</th>
              <th className={thEnd} />
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={7}>{t("wd.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr key={row.id} className="border-b border-line last:border-0">
                <td className={`${td} num`}>{shortId(row.id)}</td>
                <td className={td}>{row.token}</td>
                <td className={`${td} num text-right`}>{row.amount}</td>
                <td className={`${td} num`}>{shortId(row.destination)}</td>
                <td className={td}>
                  <StatusBadge code={row.status} empty="kyc.party.unknown" />
                </td>
                <td className={`${td} num text-text-dim`}>{formatWhen(row.created_at, locale)}</td>
                <td className={tdEnd}>
                  <Button
                    type="button"
                    disabled={!staff?.may_approve}
                    onClick={() => opsFetch("/ops/withdrawals/approve", { method: "POST", body: JSON.stringify({ id: row.id }) })}
                  >
                    {t("wd.approve")}
                  </Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
    </Shell>
  );
}
