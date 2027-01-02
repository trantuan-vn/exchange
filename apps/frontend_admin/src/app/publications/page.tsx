"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DualBlock, TabBar, Toast } from "@/components/desk";
import { Button, EmptyRow, Note, PageHeader, Panel, StatusBadge, fieldClass, td, th } from "@/components/ui";
import { dualBody, dualMessage, hasRole, loadStaff, opsJson, reasonError, type DualPending } from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

const CODES = [
  "risk",
  "issuance",
  "custody",
  "trading",
  "house",
  "aml",
  "disclosure",
  "control",
  "surveillance",
  "complaints",
];
const PUBLIC = new Set(["issuance", "custody", "trading", "disclosure", "complaints"]);

export default function PublicationsPage() {
  const { t, locale } = useI18n();
  const [procedures, setProcedures] = useState<Array<{ code: string; status: string }>>([]);
  const [disclosures, setDisclosures] = useState<
    Array<{ id: string; kind: string; title: string | null; published_at: string | null }>
  >([]);
  const [incidents, setIncidents] = useState<
    Array<{
      id: string;
      level: string;
      customer_impact: boolean;
      opened_at: string;
      reason: string;
      market_id: string | null;
    }>
  >([]);
  const [code, setCode] = useState("risk");
  const [status, setStatus] = useState("in_dossier");
  const [kind, setKind] = useState("knowledge");
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [level, setLevel] = useState("S3");
  const [impact, setImpact] = useState(false);
  const [reason, setReason] = useState("");
  const [noteId, setNoteId] = useState("");
  const [note, setNote] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [tab, setTab] = useState("procedures");
  const staff = typeof window === "undefined" ? null : loadStaff();

  async function load() {
    const proc = await opsJson<{ procedures?: Array<{ code: string; status: string }> }>("/ops/procedures");
    setProcedures(proc.ok ? (proc.body.procedures ?? []) : []);
    const disc = await opsJson<{
      disclosures?: Array<{ id: string; kind: string; title: string | null; published_at: string | null }>;
    }>("/ops/disclosures");
    setDisclosures(disc.ok ? (disc.body.disclosures ?? []) : []);
    const inc = await opsJson<{
      incidents?: Array<{
        id: string;
        level: string;
        customer_impact: boolean;
        opened_at: string;
        reason: string;
        market_id: string | null;
      }>;
    }>("/ops/incidents");
    setIncidents(inc.ok ? (inc.body.incidents ?? []) : []);
  }

  useEffect(() => {
    void load();
    void opsJson<{ open?: DualPending[] }>("/ops/dual").then((body) => {
      const waiting = body.ok ? (body.body.open ?? []) : [];
      const disclosure = waiting.find((item) => item.kind === "disclosure");
      const pendingKind = disclosure?.payload?.kind;
      if (typeof pendingKind === "string") {
        setKind(pendingKind);
        setTab("disclosures");
      }
      const procedure = waiting.find((item) => item.kind === "procedure");
      if (procedure?.target) {
        const [nextCode, nextStatus] = procedure.target.split(":");
        if (nextCode) setCode(nextCode);
        if (nextStatus) setStatus(nextStatus);
      }
    });
  }, []);

  const due = incidents.find((row) => row.customer_impact);
  const late = due ? Date.now() - new Date(due.opened_at).getTime() > 24 * 3600 * 1000 : false;
  const needsSecond = kind === "listing" || kind === "incident" || kind === "abnormal";

  async function insertProcedure(pending?: DualPending | null) {
    const {
      ok,
      status: http,
      body: next,
    } = await opsJson<{ code?: string }>("/ops/procedures", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { code, status })),
    });
    setMessage(
      dualMessage(ok, http, next.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
    if (ok) await load();
  }

  async function publish(pending?: DualPending | null) {
    const {
      ok,
      status: http,
      body: next,
    } = await opsJson<{ code?: string }>("/ops/disclosures", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { kind, title, body })),
    });
    setMessage(
      dualMessage(ok, http, next.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
    if (ok) await load();
  }

  async function openIncident() {
    const problem = reasonError(reason);
    if (problem) return setMessage(t(problem));
    const { ok } = await opsJson("/ops/incidents", {
      method: "POST",
      body: JSON.stringify({ level, customer_impact: impact, reason, drill: false }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
    if (ok) await load();
  }

  async function addNote() {
    const { ok } = await opsJson("/ops/incidents/note", {
      method: "POST",
      body: JSON.stringify({ id: noteId, kind: "progress", note }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
  }

  return (
    <Shell roles={["legal", "market"]}>
      <PageHeader title={t("nav.publications")} />
      {due && <Note tone={late ? "danger" : "warn"}>{late ? t("pub.late") : t("pub.due")}</Note>}
      <TabBar
        tabs={[
          { id: "procedures", label: t("desk.procedures") },
          { id: "disclosures", label: t("desk.disclosures") },
          { id: "incidents", label: t("desk.incidents") },
        ]}
        value={tab}
        onChange={setTab}
      />
      {tab === "procedures" && (hasRole(staff, "legal") || hasRole(staff, "market")) && (
        <>
          <Panel className={due ? "mt-4" : undefined}>
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("pub.col.code")}</th>
                  <th className={th}>{t("pub.col.status")}</th>
                </tr>
              </thead>
              <tbody>
                {CODES.map((item) => {
                  const row = procedures.find((entry) => entry.code === item);
                  return (
                    <tr key={item} className="border-b border-line last:border-0">
                      <td className={`${td} num`}>{item}</td>
                      <td className={td}>
                        <StatusBadge code={row?.status} empty="kyc.party.unknown" />
                        {row?.status === "issued" && PUBLIC.has(item) ? (
                          <span className="ml-2 text-xs text-text-dim">{t("pub.viewCustomer")}</span>
                        ) : null}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </Panel>
          <div className="mt-4 max-w-lg space-y-3">
            <p className="text-sm text-text-dim">{t("pub.hashHint")}</p>
            <select className={fieldClass} value={code} onChange={(event) => setCode(event.target.value)}>
              {CODES.map((item) => (
                <option key={item} value={item}>
                  {item}
                </option>
              ))}
            </select>
            <select className={fieldClass} value={status} onChange={(event) => setStatus(event.target.value)}>
              <option value="in_dossier">{t("status.in_dossier")}</option>
              <option value="issued">{t("status.issued")}</option>
            </select>
            <DualBlock
              role="legal"
              kind="procedure"
              target={`${code}:${status}`}
              disabled={!staff?.may_approve}
              onConfirm={(pending) => void insertProcedure(pending)}
              confirmLabel={t("pub.insert")}
            />
          </div>
        </>
      )}
      {tab === "disclosures" && (hasRole(staff, "legal") || hasRole(staff, "market")) && (
        <>
          <h2 className="mb-2 text-lg font-medium">{t("pub.disclosures")}</h2>
          <Panel>
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("pub.kind")}</th>
                  <th className={th}>{t("pub.title")}</th>
                  <th className={th}>{t("wd.col.time")}</th>
                </tr>
              </thead>
              <tbody>
                {disclosures.length === 0 && <EmptyRow colSpan={3}>{t("pub.empty")}</EmptyRow>}
                {disclosures.map((row) => (
                  <tr key={row.id} className="border-b border-line last:border-0">
                    <td className={td}>{row.kind}</td>
                    <td className={td}>{row.title}</td>
                    <td className={`${td} num text-text-dim`}>{formatWhen(row.published_at, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Panel>
          <div className="mt-4 max-w-lg space-y-3">
            <select className={fieldClass} value={kind} onChange={(event) => setKind(event.target.value)}>
              <option value="knowledge">knowledge</option>
              <option value="financial">financial</option>
              <option value="listing">listing</option>
              <option value="incident">incident</option>
              <option value="abnormal">abnormal</option>
            </select>
            <input
              className={fieldClass}
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              placeholder={t("pub.title")}
            />
            <textarea
              className="h-24 w-full rounded-md border border-line bg-surface-2 p-2 text-sm"
              value={body}
              onChange={(event) => setBody(event.target.value)}
            />
            {needsSecond ? (
              <DualBlock
                role={kind === "listing" ? "market" : "legal"}
                peerRole="market"
                kind="disclosure"
                target={`${kind}:00000000-0000-0000-0000-000000000000:00000000-0000-0000-0000-000000000000`}
                disabled={!staff?.may_approve}
                onConfirm={(pending) => void publish(pending)}
                confirmLabel={t("pub.publish")}
              />
            ) : (
              <Button type="button" disabled={!staff?.may_approve} onClick={() => void publish()}>
                {t("pub.publish")}
              </Button>
            )}
          </div>
        </>
      )}
      {tab === "incidents" && (
        <>
          <h2 className="mb-2 text-lg font-medium">{t("pub.incidents")}</h2>
          <Panel>
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("pub.level")}</th>
                  <th className={th}>{t("pub.impact")}</th>
                  <th className={th}>{t("wd.col.time")}</th>
                  <th className={th}>{t("reason.label")}</th>
                </tr>
              </thead>
              <tbody>
                {incidents.length === 0 && <EmptyRow colSpan={4}>{t("pub.empty")}</EmptyRow>}
                {incidents.map((row) => (
                  <tr key={row.id} className="border-b border-line last:border-0">
                    <td className={td}>{row.level}</td>
                    <td className={td}>{row.customer_impact ? t("params.on") : t("params.off")}</td>
                    <td className={`${td} num text-text-dim`}>{formatWhen(row.opened_at, locale)}</td>
                    <td className={td}>{row.reason}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Panel>
          {hasRole(staff, "market") && (
            <div className="mt-4 max-w-lg space-y-3">
              <select className={fieldClass} value={level} onChange={(event) => setLevel(event.target.value)}>
                <option value="S1">S1</option>
                <option value="S2">S2</option>
                <option value="S3">S3</option>
              </select>
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={impact} onChange={(event) => setImpact(event.target.checked)} />
                {t("pub.impact")}
              </label>
              <ReasonBox value={reason} onChange={setReason} />
              <Button type="button" onClick={() => void openIncident()}>
                {t("pub.openIncident")}
              </Button>
              <input
                className={fieldClass}
                value={noteId}
                onChange={(event) => setNoteId(event.target.value)}
                placeholder="id"
              />
              <input
                className={fieldClass}
                value={note}
                onChange={(event) => setNote(event.target.value)}
                placeholder={t("pub.note")}
              />
              <Button type="button" onClick={() => void addNote()}>
                {t("pub.note")}
              </Button>
            </div>
          )}
        </>
      )}
      <Toast text={message} />
    </Shell>
  );
}
