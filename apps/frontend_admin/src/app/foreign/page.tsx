"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { DualBlock, Toast } from "@/components/desk";
import { PageHeader, Panel, fieldClass } from "@/components/ui";
import { loadStaff, opsJson } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";

export default function ForeignPage() {
  const { t } = useI18n();
  const [venue, setVenue] = useState("");
  const [actor, setActor] = useState("");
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

  useEffect(() => {
    setVenue(loadStaff()?.venue_id ?? "");
  }, []);
  const vietnam = venue === "vn" || venue === "internal" || venue === "";

  const post = async (path: string, body: Record<string, unknown>) => {
    const { ok, body: next } = await opsJson<{ code?: string }>(path, {
      method: "POST",
      body: JSON.stringify(body),
    });
    setNote(ok ? t("action.recorded") : next.code === "SELF_APPROVAL" ? t("kyc.self") : t("kyc.forbidden"));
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
            <DualBlock role="legal" actorB={actor} onActorB={setActor} showConfirm={false} />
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
            <button
              type="button"
              className="h-9 rounded-md bg-surface-2 px-3 text-sm"
              disabled={!actor || !quote || !region}
              onClick={() =>
                void post("/ops/venue/seal", {
                  actor_b: actor,
                  quote_ticker: quote,
                  quote_kind: kind,
                  quote_decimals: Number(decimals),
                  data_region: region,
                  retention_years: Number(years),
                })
              }
            >
              {t("foreign.seal")}
            </button>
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
            <button
              type="button"
              className="h-9 rounded-md bg-surface-2 px-3 text-sm"
              disabled={!actor}
              onClick={() =>
                void post("/ops/foreign/authorization", {
                  actor_b: actor,
                  license_ref: license,
                  region_attestation_ref: regionAttest,
                  cold_key_ref: cold,
                  pentest_ref: pentest,
                  log_sink_ref: logs,
                  fiat_rail_ref: fiat,
                  test_fixture: false,
                })
              }
            >
              {t("foreign.auth")}
            </button>
            <button
              type="button"
              className="h-9 rounded-md bg-surface-2 px-3 text-sm"
              disabled={!actor}
              onClick={() => void post("/ops/foreign/arm", { actor_b: actor })}
            >
              {t("foreign.arm")}
            </button>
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
            <button
              type="button"
              className="h-9 rounded-md bg-surface-2 px-3 text-sm"
              disabled={!actor || !clause || !effective}
              onClick={() =>
                void post("/ops/liquidity/permits", {
                  actor_b: actor,
                  mode,
                  license_clause_ref: clause,
                  effective_at: effective,
                })
              }
            >
              {t("foreign.permit")}
            </button>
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
            <button
              type="button"
              className="h-9 rounded-md bg-surface-2 px-3 text-sm"
              disabled={!actor || !taxAt}
              onClick={() => void post("/ops/tax/policies", { actor_b: actor, bps: Number(bps), effective_at: taxAt })}
            >
              {t("foreign.tax")}
            </button>
            <Toast text={note} />
          </>
        )}
      </Panel>
    </Shell>
  );
}
