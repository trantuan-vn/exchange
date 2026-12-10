"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { Button, EmptyRow, PageHeader, Panel, StatusBadge, fieldClass, td, tdEnd, th, thEnd } from "@/components/ui";
import { hasRole, loadStaff, opsFetch, reasonError } from "@/lib/ops";
import { formatWhen, shortId, statusKey } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Row = { account_id: string; party_kind: string | null; submitted_at: string | null; screening: string | null };

export default function KycPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const [view, setView] = useState<Record<string, unknown> | null>(null);
  const [reason, setReason] = useState("");
  const [actorB, setActorB] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();
  const allowed = hasRole(staff, "kyc");

  useEffect(() => {
    if (!allowed) return;
    opsFetch("/ops/kyc/queue")
      .then((response) => response.json())
      .then((body) => setRows(body.queue ?? []))
      .catch(() => setRows([]));
  }, [allowed]);

  async function open(accountId: string) {
    const response = await opsFetch("/ops/kyc/view", { method: "POST", body: JSON.stringify({ account_id: accountId }) });
    setView(await response.json());
  }

  async function decide(accountId: string, status: string) {
    const problem = reasonError(reason);
    if (problem) {
      setMessage(t(problem));
      return;
    }
    const response = await opsFetch("/ops/kyc/decide", {
      method: "POST",
      body: JSON.stringify({ account_id: accountId, status, reason, actor_b: actorB || null }),
    });
    const body = await response.json().catch(() => ({}));
    if (!response.ok) {
      setMessage(
        body.code === "SELF_APPROVAL" ? t("kyc.self") : body.code === "APPROVAL_NEEDS_SECOND" ? t("kyc.needsSecond") : t("kyc.forbidden")
      );
    } else setMessage(t("action.recorded"));
  }

  return (
    <Shell role="kyc">
      <PageHeader title={t("nav.kyc")} />
      <Panel>
        <table className="w-full min-w-[640px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("kyc.col.account")}</th>
              <th className={th}>{t("kyc.col.party")}</th>
              <th className={th}>{t("kyc.col.screen")}</th>
              <th className={th}>{t("kyc.col.submitted")}</th>
              <th className={thEnd} />
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={5}>{t("kyc.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr key={row.account_id} className="border-b border-line last:border-0">
                <td className={`${td} num`}>{shortId(row.account_id)}</td>
                <td className={td}>
                  {statusKey(row.party_kind) ? <StatusBadge code={row.party_kind} empty="kyc.party.unknown" /> : t("kyc.party.unknown")}
                </td>
                <td className={td}>
                  <StatusBadge code={row.screening} empty="kyc.screen.none" />
                </td>
                <td className={`${td} num text-text-dim`}>{formatWhen(row.submitted_at, locale)}</td>
                <td className={tdEnd}>
                  <Button type="button" variant="ghost" onClick={() => open(row.account_id)}>
                    {t("action.open")}
                  </Button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      {view && <Dossier view={view} onClose={() => setView(null)} />}
      <Panel className="mt-4 max-w-lg p-4">
        <div className="space-y-3">
          <ReasonBox value={reason} onChange={setReason} />
          <input
            value={actorB}
            onChange={(event) => setActorB(event.target.value)}
            placeholder={t("reason.actorB")}
            className={fieldClass}
          />
          <Button
            type="button"
            disabled={!staff?.may_approve || rows.length === 0}
            onClick={() => rows[0] && decide(rows[0].account_id, "approved")}
          >
            {t("kyc.confirmSecond")}
          </Button>
          {!staff?.may_approve && <p className="text-sm text-warn">{t("header.cooloff")}</p>}
          {message && <p className="text-sm">{message}</p>}
        </div>
      </Panel>
    </Shell>
  );
}

function Dossier({ view, onClose }: { view: Record<string, unknown>; onClose: () => void }) {
  const { t, locale } = useI18n();
  const staff = loadStaff();
  const documents = Array.isArray(view.documents) ? view.documents : [];
  const when = new Date().toLocaleString(locale === "en" ? "en-GB" : "vi-VN");
  return (
    <Panel className="mt-4 p-4">
      <div className="flex items-center justify-between gap-3">
        <p className="text-sm">
          {t("kyc.status")} <StatusBadge code={String(view.status)} empty="kyc.party.unknown" />
        </p>
        <Button type="button" variant="ghost" onClick={onClose}>
          {t("action.close")}
        </Button>
      </div>
      <div className="mt-3 grid gap-3 sm:grid-cols-2">
        {documents.map((document) => {
          const row = document as { id?: string; content_type?: string; bytes_base64?: string };
          if (!row.bytes_base64) return null;
          return (
            <div key={row.id} className="relative inline-block overflow-hidden rounded-md border border-line bg-canvas">
              <img alt="" src={`data:${row.content_type};base64,${row.bytes_base64}`} className="max-h-64 w-full object-contain" />
              <span className="pointer-events-none absolute inset-0 flex items-center justify-center">
                <span className="-rotate-12 text-center text-sm font-medium text-warn">
                  {staff?.display_name}
                  <br />
                  {when}
                </span>
              </span>
            </div>
          );
        })}
      </div>
    </Panel>
  );
}
