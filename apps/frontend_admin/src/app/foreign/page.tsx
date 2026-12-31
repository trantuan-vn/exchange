"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { DualBlock, Toast } from "@/components/desk";
import { PageHeader, Panel, fieldClass } from "@/components/ui";
import { dualBody, dualMessage, loadStaff, opsJson, type DualPending } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";

export default function ForeignPage() {
  const { t } = useI18n();
  const [venue, setVenue] = useState("");
  const [quote, setQuote] = useState("");
  const [kind, setKind] = useState("crypto");
  const [decimals, setDecimals] = useState("6");
  const [region, setRegion] = useState("");
  const [years, setYears] = useState("7");
  const [license, setLicense] = useState("");
  const [regionAttest, setRegionAttest] = useState("");
  const [cold, setCold] = useState("");
  const [pentest, setPentest] = useState("");
  const [logs, setLogs] = useState("");
  const [fiat, setFiat] = useState("");
  const [mode, setMode] = useState("house_only");
  const [clause, setClause] = useState("");
  const [effective, setEffective] = useState("");
  const [bps, setBps] = useState("0");
  const [taxAt, setTaxAt] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();
  const venueKey = staff?.venue_id ?? venue;

  useEffect(() => {
    setVenue(loadStaff()?.venue_id ?? "");
    void opsJson<{ open?: DualPending[] }>("/ops/dual").then((body) => {
      const waiting = body.ok ? (body.body.open ?? []) : [];
      const permit = waiting.find((item) => item.kind === "liquidity_permit");
      if (permit?.target) {
        const [nextMode, nextEffective] = permit.target.split(":");
        if (nextMode) setMode(nextMode);
        if (nextEffective) setEffective(permit.target.slice(nextMode.length + 1));
      }
      const tax = waiting.find((item) => item.kind === "tax_policy");
      if (tax?.target) {
        const split = tax.target.indexOf(":");
        if (split > 0) {
          setBps(tax.target.slice(0, split));
          setTaxAt(tax.target.slice(split + 1));
        }
      }
    });
  }, []);
  const vietnam = venue === "vn" || venue === "internal" || venue === "";

  const post = async (path: string, body: Record<string, unknown>, pending?: DualPending | null) => {
    const {
      ok,
      status,
      body: next,
    } = await opsJson<{ code?: string }>(path, {
      method: "POST",
      body: JSON.stringify(dualBody(pending, body)),
    });
    setNote(
      dualMessage(ok, status, next.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
  };

  return (
    <Shell>
      <PageHeader title={t("nav.foreign")} />
      <Panel className="max-w-xl space-y-4 p-4">
        {vietnam ? (
          <p className="text-sm text-text">{t("foreign.vn")}</p>
        ) : (
          <>
            <p className="text-sm text-text-dim">{t("foreign.lead")}</p>
            <h2 className="text-sm font-medium">{t("foreign.seal")}</h2>
            <input
              className={fieldClass}
              value={quote}
              onChange={(event) => setQuote(event.target.value)}
              placeholder={t("foreign.quote")}
            />
            <input
              className={fieldClass}
              value={kind}
              onChange={(event) => setKind(event.target.value)}
              placeholder="quote_kind"
            />
            <input
              className={fieldClass}
              value={decimals}
              onChange={(event) => setDecimals(event.target.value)}
              placeholder="quote_decimals"
            />
            <input
              className={fieldClass}
              value={region}
              onChange={(event) => setRegion(event.target.value)}
              placeholder={t("foreign.region")}
            />
            <input
              className={fieldClass}
              value={years}
              onChange={(event) => setYears(event.target.value)}
              placeholder="retention_years"
            />
            <DualBlock
              role="legal"
              peerRole="engineering"
              kind="venue_seal"
              target={venueKey}
              disabled={!staff?.may_approve || !quote || !region}
              confirmLabel={t("foreign.seal")}
              onConfirm={(pending) =>
                void post(
                  "/ops/venue/seal",
                  {
                    quote_ticker: quote,
                    quote_kind: kind,
                    quote_decimals: Number(decimals),
                    data_region: region,
                    retention_years: Number(years),
                  },
                  pending
                )
              }
            />
            <h2 className="text-sm font-medium">{t("foreign.auth")}</h2>
            <input
              className={fieldClass}
              value={license}
              onChange={(event) => setLicense(event.target.value)}
              placeholder="license_ref"
            />
            <input
              className={fieldClass}
              value={regionAttest}
              onChange={(event) => setRegionAttest(event.target.value)}
              placeholder="region_attestation_ref"
            />
            <input
              className={fieldClass}
              value={cold}
              onChange={(event) => setCold(event.target.value)}
              placeholder="cold_key_ref"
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
              value={fiat}
              onChange={(event) => setFiat(event.target.value)}
              placeholder="fiat_rail_ref"
            />
            <DualBlock
              role="legal"
              peerRole="engineering"
              kind="foreign_authorization"
              target={venueKey}
              disabled={!staff?.may_approve}
              confirmLabel={t("foreign.auth")}
              onConfirm={(pending) =>
                void post(
                  "/ops/foreign/authorization",
                  {
                    license_ref: license,
                    region_attestation_ref: regionAttest,
                    cold_key_ref: cold,
                    pentest_ref: pentest,
                    log_sink_ref: logs,
                    fiat_rail_ref: fiat,
                    test_fixture: false,
                  },
                  pending
                )
              }
            />
            <DualBlock
              role="legal"
              peerRole="engineering"
              kind="foreign_arm"
              target={venueKey}
              disabled={!staff?.may_approve}
              confirmLabel={t("foreign.arm")}
              onConfirm={(pending) => void post("/ops/foreign/arm", {}, pending)}
            />
            <h2 className="text-sm font-medium">{t("foreign.permit")}</h2>
            <input
              className={fieldClass}
              value={mode}
              onChange={(event) => setMode(event.target.value)}
              placeholder="mode"
            />
            <input
              className={fieldClass}
              value={clause}
              onChange={(event) => setClause(event.target.value)}
              placeholder="license_clause_ref"
            />
            <input
              className={fieldClass}
              value={effective}
              onChange={(event) => setEffective(event.target.value)}
              placeholder="effective_at RFC3339"
            />
            <DualBlock
              role="legal"
              peerRole="market"
              kind="liquidity_permit"
              target={`${mode}:${effective}`}
              disabled={!staff?.may_approve || !clause || !effective}
              confirmLabel={t("foreign.permit")}
              onConfirm={(pending) =>
                void post(
                  "/ops/liquidity/permits",
                  {
                    mode,
                    license_clause_ref: clause,
                    effective_at: effective,
                  },
                  pending
                )
              }
            />
            <h2 className="text-sm font-medium">{t("foreign.tax")}</h2>
            <input
              className={fieldClass}
              value={bps}
              onChange={(event) => setBps(event.target.value)}
              placeholder="bps"
            />
            <input
              className={fieldClass}
              value={taxAt}
              onChange={(event) => setTaxAt(event.target.value)}
              placeholder="effective_at RFC3339"
            />
            <DualBlock
              role="legal"
              peerRole="reconciliation"
              kind="tax_policy"
              target={`${Number(bps)}:${taxAt}`}
              disabled={!staff?.may_approve || !taxAt}
              confirmLabel={t("foreign.tax")}
              onConfirm={(pending) =>
                void post("/ops/tax/policies", { bps: Number(bps), effective_at: taxAt }, pending)
              }
            />
            <Toast text={note} />
          </>
        )}
      </Panel>
    </Shell>
  );
}
