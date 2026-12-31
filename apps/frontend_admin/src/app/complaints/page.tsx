"use client";

import { useEffect, useMemo, useState } from "react";
import { Shell } from "@/components/Shell";
import { Drawer, FilterBar, FilterField, Toast } from "@/components/desk";
import { Button, EmptyRow, PageHeader, Panel, StatusBadge, fieldClass, td, th } from "@/components/ui";
import { UnmatchedFiat } from "@/components/UnmatchedFiat";
import { loadStaff, opsJson } from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Row = { id: string; code: string; subject: string; body: string; state: string; opened_at?: string };
type Detail = {
  id: string;
  code: string;
  subject: string;
  body: string;
  opened_at: string;
  due_at: string | null;
  events: Array<{ kind: string; actor_staff_id: string; outcome: string | null; result: string | null; at: string }>;
};

export default function ComplaintsPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const [group, setGroup] = useState("open");
  const [search, setSearch] = useState("");
  const [detail, setDetail] = useState<Detail | null>(null);
  const [outcome, setOutcome] = useState("upheld");
  const [result, setResult] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();

  async function load() {
    const { ok, body } = await opsJson<{ complaints?: Row[] }>("/ops/complaints");
    setRows(ok ? (body.complaints ?? []) : []);
  }

  useEffect(() => {
    void load();
  }, []);

  async function open(id: string) {
    const { ok, body } = await opsJson<Detail>(`/ops/complaints/${id}`);
    if (ok) setDetail(body);
  }

  const named = (row: { subject: string; body: string }) =>
    staff ? row.subject.includes(staff.display_name) || row.body.includes(staff.display_name) : false;

  const visible = useMemo(() => {
    return rows.filter((row) => {
      const state = row.state === "resolved" ? "resolved" : row.state === "assigned" ? "assigned" : "open";
      if (group && state !== group) return false;
      if (search && !row.code.toLowerCase().includes(search.toLowerCase())) return false;
      return true;
    });
  }, [rows, group, search]);

  async function assign() {
    if (!detail) return;
    const { ok } = await opsJson("/ops/complaints/assign", { method: "POST", body: JSON.stringify({ id: detail.id }) });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
    if (ok) {
      await open(detail.id);
      await load();
    }
  }

  async function resolve() {
    if (!detail) return;
    if (result.trim().length < 1 || result.trim().length > 2000) {
      setMessage(t("reason.required"));
      return;
    }
    const { ok } = await opsJson("/ops/complaints/resolve", {
      method: "POST",
      body: JSON.stringify({ id: detail.id, outcome, result }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
    if (ok) {
      setDetail(null);
      setResult("");
      await load();
    }
  }

  const last = detail?.events.at(-1);
  const closed = last?.kind === "resolved";

  return (
    <Shell role="support">
      <PageHeader title={t("nav.complaints")} />
      <UnmatchedFiat canAct={false} />
      <FilterBar>
        <FilterField label={t("complaints.col.state")}>
          <select className={fieldClass} value={group} onChange={(event) => setGroup(event.target.value)}>
            <option value="open">{t("complaints.unassigned")}</option>
            <option value="assigned">{t("complaints.doing")}</option>
            <option value="resolved">{t("complaints.done")}</option>
            <option value="">{t("list.all")}</option>
          </select>
        </FilterField>
        <FilterField label={t("list.search")}>
          <input className={fieldClass} value={search} onChange={(event) => setSearch(event.target.value)} />
        </FilterField>
      </FilterBar>
      <Panel>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("complaints.col.code")}</th>
              <th className={th}>{t("complaints.col.state")}</th>
              <th className={th}>{t("complaints.col.subject")}</th>
            </tr>
          </thead>
          <tbody>
            {visible.length === 0 && <EmptyRow colSpan={3}>{t("complaints.empty")}</EmptyRow>}
            {visible.map((row) => (
              <tr
                key={row.id}
                className="cursor-pointer border-b border-line last:border-0 hover:bg-surface-2"
                onClick={() => void open(row.id)}
              >
                <td className={`${td} num`}>{row.code}</td>
                <td className={td}>
                  <StatusBadge
                    code={row.state === "resolved" ? "resolved" : row.state === "assigned" ? "assigned" : "open"}
                    empty="kyc.party.unknown"
                  />
                </td>
                <td className={td}>{row.subject}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <Toast text={message} />
      {detail && (
        <Drawer title={detail.code} onClose={() => setDetail(null)}>
          <p className="text-sm font-medium">{detail.subject}</p>
          <p className="mt-2 whitespace-pre-wrap text-sm">{detail.body}</p>
          <p className="mt-3 text-sm text-text-dim">
            {t("complaints.due")} {formatWhen(detail.due_at, locale)}
          </p>
          <p className="mt-1 text-sm text-text-dim">
            {t("complaints.assignee")}{" "}
            {detail.events.find((event) => event.kind === "assigned")?.actor_staff_id.slice(0, 8) ?? "—"}
          </p>
          {named(detail) && <p className="mt-3 text-sm text-warn">{t("complaints.named")}</p>}
          {!closed && !named(detail) && last?.kind !== "assigned" && (
            <Button type="button" className="mt-4" onClick={() => void assign()}>
              {t("complaints.take")}
            </Button>
          )}
          {!closed && !named(detail) && (
            <div className="mt-4 space-y-3">
              <select className={fieldClass} value={outcome} onChange={(event) => setOutcome(event.target.value)}>
                <option value="upheld">{t("complaints.upheld")}</option>
                <option value="rejected">{t("complaints.rejected")}</option>
              </select>
              <label className="block text-sm">
                <span className="text-xs text-text-dim">{t("complaints.result")}</span>
                <textarea
                  value={result}
                  maxLength={2000}
                  onChange={(event) => setResult(event.target.value)}
                  className="mt-1 h-24 w-full rounded-md border border-line bg-surface-2 p-2 text-sm"
                />
              </label>
              <Button type="button" onClick={() => void resolve()}>
                {t("complaints.resolve")}
              </Button>
            </div>
          )}
        </Drawer>
      )}
    </Shell>
  );
}
