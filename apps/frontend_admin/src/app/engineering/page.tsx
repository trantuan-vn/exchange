"use client";

import { useCallback, useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { FilterBar, FilterField, MoreButton } from "@/components/desk";
import { EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { opsJson, queryString, toRfc3339 } from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Event = { id: number; action: string; at: string };

export default function EngineeringPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Event[]>([]);
  const [action, setAction] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [more, setMore] = useState(false);

  const load = useCallback(
    async (cursor?: number) => {
      const { ok, body } = await opsJson<{ events?: Event[] }>(
        `/ops/engineering${queryString({
          action: action.trim() || undefined,
          from: from ? toRfc3339(from) : undefined,
          to: to ? toRfc3339(to) : undefined,
          limit: 50,
          cursor,
        })}`
      );
      const next = ok ? (body.events ?? []) : [];
      setRows((current) => (cursor ? [...current, ...next] : next));
      setMore(next.length === 50);
    },
    [action, from, to]
  );

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <Shell role="engineering">
      <PageHeader title={t("nav.engineering")} />
      <FilterBar>
        <FilterField label={t("eng.col.action")}>
          <input className={fieldClass} value={action} onChange={(event) => setAction(event.target.value)} />
        </FilterField>
        <FilterField label={t("list.from")}>
          <input
            className={fieldClass}
            type="datetime-local"
            value={from}
            onChange={(event) => setFrom(event.target.value)}
          />
        </FilterField>
        <FilterField label={t("list.to")}>
          <input
            className={fieldClass}
            type="datetime-local"
            value={to}
            onChange={(event) => setTo(event.target.value)}
          />
        </FilterField>
      </FilterBar>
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
            {rows.map((row) => (
              <tr key={row.id} className="border-b border-line last:border-0">
                <td className={`${td} num`}>{row.action}</td>
                <td className={`${td} num text-text-dim`}>{formatWhen(row.at, locale)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <MoreButton show={more} onClick={() => void load(rows[rows.length - 1]?.id)} />
    </Shell>
  );
}
