"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { Badge, EmptyRow, PageHeader, Panel, td, th } from "@/components/ui";
import { opsFetch } from "@/lib/ops";
import { roleKey } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Row = { id: string; display_name: string; roles: string[] };

export default function StaffPage() {
  const { t } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  useEffect(() => {
    opsFetch("/ops/staff")
      .then((response) => response.json())
      .then((body) => setRows(body.staff ?? []))
      .catch(() => setRows([]));
  }, []);
  return (
    <Shell role="legal">
      <PageHeader title={t("nav.staff")} hint={t("staff.hint")} />
      <Panel>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("staff.col.name")}</th>
              <th className={th}>{t("staff.col.roles")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={2}>{t("staff.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr key={row.id} className="border-b border-line last:border-0">
                <td className={td}>{row.display_name}</td>
                <td className={td}>
                  {row.roles.length === 0 ? (
                    <span className="text-text-dim">{t("staff.none")}</span>
                  ) : (
                    <span className="flex flex-wrap gap-1">
                      {row.roles.map((role) => {
                        const key = roleKey(role);
                        return (
                          <Badge key={role} tone="neutral">
                            {key ? t(key) : role}
                          </Badge>
                        );
                      })}
                    </span>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
    </Shell>
  );
}
