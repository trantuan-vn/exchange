"use client";

import Link from "next/link";
import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { Drawer, FilterBar, FilterField, MoreButton, Toast } from "@/components/desk";
import { Badge, Button, EmptyRow, PageHeader, Panel, StatusBadge, fieldClass, td, th } from "@/components/ui";
import { opsJson, queryString, reasonError } from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Alert = { id: string; rule: string; created_at: string; closed: boolean };
type Detail = {
  id: string;
  rule: string;
  created_at: string;
  detail: Record<string, unknown>;
  disposition: { outcome: string; note: string; at: string } | null;
};

const PAGE = 50;
const RULES = [
  "wash",
  "cancel_burst",
  "price_push",
  "risky_withdraw",
  "shared_device",
  "pass_through",
  "house_dominance",
];

export default function SurveillancePage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Alert[]>([]);
  const [rule, setRule] = useState("");
  const [open, setOpen] = useState("true");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [cursor, setCursor] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [account, setAccount] = useState<{ status?: string; close_only?: boolean } | null>(null);
  const [note, setNote] = useState("");
  const [outcome, setOutcome] = useState("not_suspicious");
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(
    async (nextCursor?: string | null, append = false) => {
      const { ok, body } = await opsJson<{ alerts?: Alert[] }>(
        `/ops/surveillance${queryString({
          rule: rule || undefined,
          open: open === "" ? undefined : open === "true",
          from: from ? new Date(from).toISOString() : undefined,
          to: to ? new Date(to).toISOString() : undefined,
          limit: PAGE,
          cursor: nextCursor || undefined,
        })}`
      );
      const list = ok ? (body.alerts ?? []) : [];
      setRows((current) => (append ? [...current, ...list] : list));
      setMore(list.length === PAGE);
      setCursor(list.at(-1)?.id ?? null);
    },
    [rule, open, from, to]
  );

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const nextRule = params.get("rule");
    const nextOpen = params.get("open");
    if (nextRule) setRule(nextRule);
    if (nextOpen === "true" || nextOpen === "false") setOpen(nextOpen);
    if (params.get("overdue") === "1") {
      const at = new Date(Date.now() - 4 * 60 * 60 * 1000);
      const pad = (value: number) => String(value).padStart(2, "0");
      setTo(
        `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}T${pad(at.getHours())}:${pad(at.getMinutes())}`
      );
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function openAlert(id: string) {
    const { ok, body } = await opsJson<Detail>(`/ops/surveillance/${id}`);
    if (!ok) return;
    setDetail(body);
    setAccount(null);
    const accountId = typeof body.detail?.account_id === "string" ? body.detail.account_id : null;
    if (accountId) {
      const accountBody = await opsJson<{ status?: string; close_only?: boolean }>(`/ops/accounts/${accountId}`);
      if (accountBody.ok) setAccount(accountBody.body);
    }
  }

  async function dispose() {
    if (!detail) return;
    const problem = reasonError(note);
    if (problem) return setMessage(t(problem));
    const { ok } = await opsJson("/ops/surveillance/disposition", {
      method: "POST",
      body: JSON.stringify({ alert_id: detail.id, outcome, note }),
    });
    if (!ok) return setMessage(t("kyc.forbidden"));
    setMessage(t("alerts.recorded"));
    setDetail(null);
    setNote("");
    await load();
  }

  async function closeOnly() {
    const accountId = typeof detail?.detail?.account_id === "string" ? detail.detail.account_id : null;
    if (!accountId) return;
    const { ok } = await opsJson("/ops/accounts/close-only", {
      method: "POST",
      body: JSON.stringify({ account_id: accountId, enabled: true }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
  }

  const accountId = typeof detail?.detail?.account_id === "string" ? detail.detail.account_id : null;

  return (
    <Shell role="compliance">
      <PageHeader title={t("nav.alerts")} hint={t("alerts.hint")} />
      <FilterBar>
        <FilterField label={t("alerts.filter.rule")}>
          <select className={fieldClass} value={rule} onChange={(event) => setRule(event.target.value)}>
            <option value="">{t("list.all")}</option>
            {RULES.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
        </FilterField>
        <FilterField label={t("alerts.col.state")}>
          <select className={fieldClass} value={open} onChange={(event) => setOpen(event.target.value)}>
            <option value="true">{t("alerts.filter.open")}</option>
            <option value="false">{t("alerts.filter.closed")}</option>
            <option value="">{t("list.all")}</option>
          </select>
        </FilterField>
        <FilterField label={t("list.from")}>
          <input
            type="datetime-local"
            className={fieldClass}
            value={from}
            onChange={(event) => setFrom(event.target.value)}
          />
        </FilterField>
        <FilterField label={t("list.to")}>
          <input
            type="datetime-local"
            className={fieldClass}
            value={to}
            onChange={(event) => setTo(event.target.value)}
          />
        </FilterField>
      </FilterBar>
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
            {rows.map((row) => {
              const stale = !row.closed && Date.now() - new Date(row.created_at).getTime() > 4 * 3600 * 1000;
              return (
                <tr
                  key={row.id}
                  className={cn(
                    "cursor-pointer border-b border-line last:border-0 hover:bg-surface-2",
                    stale && "bg-warn/10"
                  )}
                  onClick={() => void openAlert(row.id)}
                >
                  <td className={`${td} num`}>{shortId(row.id)}</td>
                  <td className={`${td} num`}>{row.rule}</td>
                  <td className={`${td} num text-text-dim`}>{formatWhen(row.created_at, locale)}</td>
                  <td className={td}>
                    <Badge tone={row.closed ? "neutral" : stale ? "warn" : "warn"}>
                      {row.closed ? t("alerts.closed") : t("alerts.open")}
                    </Badge>
                    {stale && <span className="ml-2 text-xs text-warn">{t("alerts.stale")}</span>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </Panel>
      <MoreButton show={more} onClick={() => void load(cursor, true)} />
      <Toast text={message} />
      {detail && (
        <Drawer
          title={t("alerts.detail")}
          onClose={() => {
            setDetail(null);
            setAccount(null);
          }}
        >
          <p className="text-sm">
            {t("alerts.col.rule")} <span className="num">{detail.rule}</span>
          </p>
          <pre className="mt-3 overflow-x-auto rounded-md border border-line bg-canvas p-3 text-xs">
            {JSON.stringify(detail.detail, null, 2)}
          </pre>
          {detail.disposition && (
            <p className="mt-3 text-sm">
              <StatusBadge code={detail.disposition.outcome} empty="kyc.party.unknown" /> {detail.disposition.note}
            </p>
          )}
          {accountId && (
            <p className="mt-3 text-sm">
              <Link className="text-brand" href={`/accounts/${accountId}?from=/surveillance`}>
                {t("alerts.account")}
              </Link>
            </p>
          )}
          {account?.status === "restricted" && (
            <div className="mt-3 space-y-2">
              <p className="text-sm text-text-dim">{t("alerts.closeOnlyHint")}</p>
              <Button type="button" variant="danger" onClick={() => void closeOnly()}>
                {t("alerts.closeOnly")}
              </Button>
            </div>
          )}
          {!detail.disposition && (
            <div className="mt-4 space-y-3">
              <select className={fieldClass} value={outcome} onChange={(event) => setOutcome(event.target.value)}>
                <option value="not_suspicious">{t("alerts.notSuspicious")}</option>
                <option value="watch">{t("alerts.watch")}</option>
                <option value="report">{t("alerts.report")}</option>
              </select>
              <ReasonBox value={note} onChange={setNote} />
              <Button type="button" onClick={() => void dispose()}>
                {t("alerts.close")}
              </Button>
            </div>
          )}
        </Drawer>
      )}
    </Shell>
  );
}
