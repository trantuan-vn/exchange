"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { DualBlock, TabBar, Toast } from "@/components/desk";
import { Button, PageHeader, Panel, fieldClass } from "@/components/ui";
import { dualBody, dualMessage, hasRole, loadStaff, opsJson, type DualPending } from "@/lib/ops";
import { useI18n, type Key } from "@/lib/i18n";

type Pilot = {
  missing?: string[];
  pilot_open?: boolean;
  house_enabled?: boolean;
  license_days?: number | null;
  pool_owed?: { token: string; owed: string }[];
};

const MISS: Record<string, Key> = {
  procedure: "pilot.miss.procedure",
  license: "pilot.miss.license",
  assessment: "pilot.miss.assessment",
  pentest: "pilot.miss.pentest",
  logs: "pilot.miss.log",
  network: "pilot.miss.network",
  cold_key: "pilot.miss.cold",
  bank_letter: "pilot.miss.bank",
  house: "pilot.miss.house",
};

export default function PilotPage() {
  const { t } = useI18n();
  const [body, setBody] = useState<Pilot | null>(null);
  const [error, setError] = useState("");
  const [license, setLicense] = useState("");
  const [granted, setGranted] = useState("");
  const [assessment, setAssessment] = useState("");
  const [pentest, setPentest] = useState("");
  const [logs, setLogs] = useState("");
  const [network, setNetwork] = useState("");
  const [cold, setCold] = useState("");
  const [bank, setBank] = useState("");
  const [drillKind, setDrillKind] = useState("restore");
  const [drillOutcome, setDrillOutcome] = useState("passed");
  const [bookDate, setBookDate] = useState("");
  const [month, setMonth] = useState("");
  const [reportId, setReportId] = useState("");
  const [mof, setMof] = useState("");
  const [mps, setMps] = useState("");
  const [sbv, setSbv] = useState("");
  const [asOf, setAsOf] = useState("");
  const [houseAddress, setHouseAddress] = useState("");
  const [houseName, setHouseName] = useState("");
  const [houseReg, setHouseReg] = useState("");
  const [houseBank, setHouseBank] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [tab, setTab] = useState("status");
  const staff = typeof window === "undefined" ? null : loadStaff();

  async function load() {
    const { ok, status, body: next } = await opsJson<Pilot>("/ops/pilot");
    if (!ok) {
      setError(String(status));
      return;
    }
    setBody(next);
  }

  useEffect(() => {
    void load();
    void opsJson<{ open?: DualPending[] }>("/ops/dual").then((body) => {
      const waiting = body.ok ? (body.body.open ?? []) : [];
      const filing = waiting.find((item) => item.kind === "filing");
      if (filing?.target) {
        setMonth(filing.target);
        setTab("filing");
      }
      const drill = waiting.find((item) => item.kind === "pilot_drill");
      if (drill?.target) {
        setDrillKind(drill.target);
        setTab("drill");
      }
      if (waiting.some((item) => item.kind === "house_open")) setTab("house");
      if (waiting.some((item) => item.kind === "pilot_authorization" || item.kind === "pilot_arm")) setTab("auth");
    });
  }, []);

  const missing = body?.missing ?? [];
  const pool = body?.pool_owed ?? [];

  async function post(path: string, payload: Record<string, unknown>, pending?: DualPending | null) {
    const {
      ok,
      status,
      body: next,
    } = await opsJson<{ code?: string }>(path, {
      method: "POST",
      body: JSON.stringify(dualBody(pending, payload)),
    });
    setMessage(
      dualMessage(ok, status, next.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
    if (ok) await load();
  }

  return (
    <Shell>
      <PageHeader title={t("nav.pilot")} />
      <TabBar
        tabs={[
          { id: "status", label: t("desk.status") },
          ...((hasRole(staff, "legal") || hasRole(staff, "market")) && body && !body.house_enabled
            ? [{ id: "house", label: t("nav.house") }]
            : []),
          ...(hasRole(staff, "legal") ||
          hasRole(staff, "engineering") ||
          hasRole(staff, "reconciliation") ||
          hasRole(staff, "compliance")
            ? [
                { id: "auth", label: t("desk.auth") },
                { id: "filing", label: t("desk.filing") },
              ]
            : []),
          ...(hasRole(staff, "engineering") || hasRole(staff, "reconciliation")
            ? [{ id: "drill", label: t("desk.drill") }]
            : []),
          ...(hasRole(staff, "reconciliation") ? [{ id: "close", label: t("desk.close") }] : []),
        ]}
        value={tab}
        onChange={setTab}
      />
      {tab === "status" && (
        <Panel className="max-w-xl p-4">
          <p className="text-sm text-text-dim">{t("pilot.lead")}</p>
          {error ? <p className="mt-3 text-sm text-text">{error}</p> : null}
          {body ? (
            <dl className="mt-4 grid gap-2 text-sm">
              <div className="flex justify-between gap-4">
                <dt className="text-text-dim">{t("nav.pilot")}</dt>
                <dd>{body.pilot_open ? t("params.on") : t("params.off")}</dd>
              </div>
              <div className="flex justify-between gap-4">
                <dt className="text-text-dim">{t("recon.pool")}</dt>
                <dd>{body.house_enabled ? t("params.on") : t("params.off")}</dd>
              </div>
              <div>
                <dt className="text-text-dim">{t("pilot.missing")}</dt>
                <dd className="mt-1 space-y-1">
                  {missing.length === 0
                    ? "—"
                    : missing.map((code) => (
                        <p key={code}>
                          {MISS[code] ? t(MISS[code]) : code} <span className="num text-xs text-text-dim">{code}</span>
                        </p>
                      ))}
                </dd>
              </div>
              <div>
                <dt className="text-text-dim">pool_owed</dt>
                <dd className="mt-1">
                  {pool.length === 0 ? "—" : pool.map((row) => `${row.token} ${row.owed}`).join(", ")}
                </dd>
              </div>
            </dl>
          ) : null}
        </Panel>
      )}
      {tab === "house" && (hasRole(staff, "legal") || hasRole(staff, "market")) && body && !body.house_enabled && (
        <div className="mt-4 max-w-xl space-y-3">
          <h2 className="text-lg font-medium">{t("house.open")}</h2>
          <input
            className={fieldClass}
            value={houseAddress}
            onChange={(event) => setHouseAddress(event.target.value)}
            placeholder={t("house.address")}
          />
          <input
            className={fieldClass}
            value={houseName}
            onChange={(event) => setHouseName(event.target.value)}
            placeholder={t("house.legalName")}
          />
          <input
            className={fieldClass}
            value={houseReg}
            onChange={(event) => setHouseReg(event.target.value)}
            placeholder={t("house.reg")}
          />
          <input
            className={fieldClass}
            value={houseBank}
            onChange={(event) => setHouseBank(event.target.value)}
            placeholder={t("house.bank")}
          />
          <DualBlock
            role="legal"
            peerRole="market"
            kind="house_open"
            target={staff?.venue_id ?? "vn"}
            disabled={!staff?.may_approve}
            confirmLabel={t("house.open")}
            onConfirm={(pending) =>
              void post(
                "/ops/house",
                {
                  signing_address: houseAddress,
                  legal_name: houseName,
                  registration_number: houseReg,
                  bank_account: houseBank || null,
                },
                pending
              )
            }
          />
        </div>
      )}
      {tab === "auth" &&
        (hasRole(staff, "legal") ||
          hasRole(staff, "engineering") ||
          hasRole(staff, "reconciliation") ||
          hasRole(staff, "compliance")) && (
          <div className="mt-4 max-w-xl space-y-3">
            <h2 className="text-lg font-medium">{t("pilot.auth")}</h2>
            <input
              className={fieldClass}
              value={license}
              onChange={(event) => setLicense(event.target.value)}
              placeholder="license_ref"
            />
            <input
              className={fieldClass}
              value={granted}
              onChange={(event) => setGranted(event.target.value)}
              placeholder="YYYY-MM-DD"
            />
            <input
              className={fieldClass}
              value={assessment}
              onChange={(event) => setAssessment(event.target.value)}
              placeholder="assessment_ref"
            />
            <input
              className={fieldClass}
              value={pentest}
              onChange={(event) => setPentest(event.target.value)}
              placeholder="pentest_ref"
            />
            <input
              className={fieldClass}
              value={logs}
              onChange={(event) => setLogs(event.target.value)}
              placeholder="log_sink_ref"
            />
            <input
              className={fieldClass}
              value={network}
              onChange={(event) => setNetwork(event.target.value)}
              placeholder="network_ref"
            />
            <input
              className={fieldClass}
              value={cold}
              onChange={(event) => setCold(event.target.value)}
              placeholder="cold_key_ref"
            />
            <input
              className={fieldClass}
              value={bank}
              onChange={(event) => setBank(event.target.value)}
              placeholder="bank_attestation_ref"
            />
            <DualBlock
              role="legal"
              peerRole="engineering"
              kind="pilot_authorization"
              target={staff?.venue_id ?? "vn"}
              disabled={!staff?.may_approve}
              onConfirm={(pending) =>
                void post(
                  "/ops/pilot/authorization",
                  {
                    license_ref: license,
                    license_granted_on: granted,
                    assessment_ref: assessment,
                    pentest_ref: pentest,
                    log_sink_ref: logs,
                    network_ref: network,
                    cold_key_ref: cold,
                    bank_attestation_ref: bank,
                    test_fixture: false,
                  },
                  pending
                )
              }
              confirmLabel={t("pilot.auth")}
            />
            <DualBlock
              role="legal"
              peerRole="reconciliation"
              kind="pilot_arm"
              target={staff?.venue_id ?? "vn"}
              disabled={!staff?.may_approve}
              onConfirm={(pending) => void post("/ops/pilot", {}, pending)}
              confirmLabel={t("pilot.arm")}
            />
          </div>
        )}
      {tab === "filing" &&
        (hasRole(staff, "legal") ||
          hasRole(staff, "engineering") ||
          hasRole(staff, "reconciliation") ||
          hasRole(staff, "compliance")) && (
          <div className="mt-4 max-w-xl space-y-3">
            <h2 className="text-lg font-medium">{t("pilot.filing")}</h2>
            <input
              className={fieldClass}
              value={month}
              onChange={(event) => setMonth(event.target.value)}
              placeholder="2026-12"
            />
            <input
              className={fieldClass}
              value={reportId}
              onChange={(event) => setReportId(event.target.value)}
              placeholder="report_id"
            />
            <input
              className={fieldClass}
              value={mof}
              onChange={(event) => setMof(event.target.value)}
              placeholder="mof_ref"
            />
            <input
              className={fieldClass}
              value={mps}
              onChange={(event) => setMps(event.target.value)}
              placeholder="mps_ref"
            />
            <input
              className={fieldClass}
              value={sbv}
              onChange={(event) => setSbv(event.target.value)}
              placeholder="sbv_ref"
            />
            <input
              className={fieldClass}
              value={asOf}
              onChange={(event) => setAsOf(event.target.value)}
              placeholder="as_of RFC3339"
            />
            <DualBlock
              role="legal"
              peerRole="compliance"
              kind="filing"
              target={month}
              disabled={!staff?.may_approve}
              onConfirm={(pending) =>
                void post(
                  "/ops/filings",
                  {
                    month,
                    report_id: reportId,
                    mof_ref: mof,
                    mps_ref: mps,
                    sbv_ref: sbv,
                    as_of: asOf,
                  },
                  pending
                )
              }
              confirmLabel={t("pilot.filing")}
            />
          </div>
        )}
      {tab === "drill" && (hasRole(staff, "engineering") || hasRole(staff, "reconciliation")) && (
        <div className="mt-4 max-w-xl space-y-3">
          <h2 className="text-lg font-medium">{t("pilot.drill")}</h2>
          <select className={fieldClass} value={drillKind} onChange={(event) => setDrillKind(event.target.value)}>
            <option value="restore">restore</option>
            <option value="hot_wallet">hot_wallet</option>
          </select>
          <select className={fieldClass} value={drillOutcome} onChange={(event) => setDrillOutcome(event.target.value)}>
            <option value="passed">passed</option>
            <option value="failed">failed</option>
          </select>
          <DualBlock
            role="engineering"
            peerRole="reconciliation"
            kind="pilot_drill"
            target={drillKind}
            disabled={!staff?.may_approve}
            onConfirm={(pending) =>
              void post(
                "/ops/pilot/drill",
                {
                  kind: drillKind,
                  outcome: drillOutcome,
                  test_fixture: false,
                },
                pending
              )
            }
            confirmLabel={t("pilot.drill")}
          />
        </div>
      )}
      {tab === "close" && hasRole(staff, "reconciliation") && (
        <div className="mt-4 max-w-xl space-y-3">
          <h2 className="text-lg font-medium">{t("pilot.close")}</h2>
          <input
            className={fieldClass}
            value={bookDate}
            onChange={(event) => setBookDate(event.target.value)}
            placeholder="YYYY-MM-DD"
          />
          <Button type="button" onClick={() => void post("/ops/daily-close", { book_date: bookDate })}>
            {t("pilot.close")}
          </Button>
        </div>
      )}
      <Toast text={message} />
    </Shell>
  );
}
