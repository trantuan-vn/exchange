"use client";

import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DualBlock, FilterBar, FilterField, TabBar, Toast } from "@/components/desk";
import { Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import {
  confirmingSeat,
  dualBody,
  dualMessage,
  hasRole,
  loadStaff,
  localInputValue,
  opsJson,
  reasonError,
  toRfc3339,
  type DualPending,
} from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n, type Key } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Tax = { withholding_bps: number; rounding: string; effective_at: string };
type Complaints = { deadline_days: number; effective_at: string };
type Travel = { travel_rule_usd_cents: number; effective_at: string };
type FxRate = {
  vnd_per_usd_numerator: string;
  vnd_per_usd_denominator: string;
  effective_at: string;
};
type Surveillance = {
  enabled: boolean;
  wash_window_seconds: number;
  cancel_window_seconds: number;
  cancel_min_count: number;
  cancel_ratio_bps: number;
  cancel_move_bps: number;
  push_window_seconds: number;
  push_min_prints: number;
  push_max_print_quote: string;
  push_band_bps: number;
  risky_window_seconds: number;
  shared_window_seconds: number;
  shared_min_accounts: number;
  pass_window_seconds: number;
  pass_near_bps: number;
  scan_interval_seconds: number;
  house_share_bps: number;
  house_window_seconds: number;
  effective_at: string;
};
type RiskCaps = {
  max_order_quote: string;
  max_open_orders: number;
  max_orders_per_minute: number;
  max_daily_loss_quote: string;
  price_band_bps: number;
  api_read_per_10s: number;
  api_trade_per_10s: number;
  user_bots_enabled: boolean;
  effective_at?: string;
};
type Circuit = {
  market_id: string;
  band_bps: number;
  window_seconds: number;
  effective_at: string;
  created_by?: string;
};
type MarketRisk = { market_id: string; max_slippage_bps: number; effective_at: string; created_by?: string };
type HouseLimit = {
  token: string;
  orders_per_second: number;
  max_atoms: string;
  effective_at: string;
  actor_a?: string;
  actor_b?: string;
};
type AssetPolicy = {
  token: string;
  confirmations_credit: number;
  confirmations_final: number;
  dust_atoms: string;
  min_withdrawal_atoms: string;
  effective_at: string;
  opening?: boolean;
  created_by?: string;
};
type PriceMark = {
  token: string;
  vnd_numerator: string;
  vnd_denominator: string;
  effective_at: string;
  created_by?: string;
};
type TokenRow = { ticker: string; name: string; decimals: number };
type Current = {
  tax?: Tax | null;
  complaints?: Complaints | null;
  surveillance?: Surveillance | null;
  travel_rule?: Travel | null;
  fx_rate?: FxRate | null;
  price_marks?: PriceMark[];
  tokens?: TokenRow[];
  risk_caps?: RiskCaps | null;
  circuit_breakers?: Circuit[];
  market_risk?: MarketRisk[];
  house_limits?: HouseLimit[];
  asset_policies?: AssetPolicy[];
  markets?: { market_id: string }[];
};
type History = {
  tax?: Tax[];
  complaints?: Complaints[];
  surveillance?: Surveillance[];
  travel_rule?: Travel[];
  fx_rate?: FxRate[];
  price_marks?: PriceMark[];
  risk_caps?: (RiskCaps & { actor_a?: string | null; actor_b?: string | null; reason?: string | null })[];
  circuit_breakers?: Circuit[];
  market_risk?: MarketRisk[];
  house_limits?: HouseLimit[];
  asset_policies?: AssetPolicy[];
};

const ROLES = ["legal", "reconciliation", "support", "compliance", "market"];

const SURV_FIELDS: { key: keyof Surveillance; label: Key }[] = [
  { key: "wash_window_seconds", label: "params.surv.wash" },
  { key: "cancel_window_seconds", label: "params.surv.cancelWindow" },
  { key: "cancel_min_count", label: "params.surv.cancelMin" },
  { key: "cancel_ratio_bps", label: "params.surv.cancelRatio" },
  { key: "cancel_move_bps", label: "params.surv.cancelMove" },
  { key: "push_window_seconds", label: "params.surv.pushWindow" },
  { key: "push_min_prints", label: "params.surv.pushPrints" },
  { key: "push_max_print_quote", label: "params.surv.pushQuote" },
  { key: "push_band_bps", label: "params.surv.pushBand" },
  { key: "risky_window_seconds", label: "params.surv.risky" },
  { key: "shared_window_seconds", label: "params.surv.sharedWindow" },
  { key: "shared_min_accounts", label: "params.surv.sharedAccounts" },
  { key: "pass_window_seconds", label: "params.surv.passWindow" },
  { key: "pass_near_bps", label: "params.surv.passNear" },
  { key: "scan_interval_seconds", label: "params.surv.scan" },
  { key: "house_share_bps", label: "params.surv.houseShare" },
  { key: "house_window_seconds", label: "params.surv.houseWindow" },
];

function amount(value: string | number, locale: string): string {
  try {
    return new Intl.NumberFormat(locale === "vi" ? "vi-VN" : "en-US").format(BigInt(value));
  } catch {
    return String(value);
  }
}

function rateLabel(row: FxRate, locale: string): string {
  if (row.vnd_per_usd_denominator === "1") return amount(row.vnd_per_usd_numerator, locale);
  return `${amount(row.vnd_per_usd_numerator, locale)} / ${amount(row.vnd_per_usd_denominator, locale)}`;
}

function markLabel(row: PriceMark, locale: string): string {
  if (row.vnd_denominator === "1") return amount(row.vnd_numerator, locale);
  return `${amount(row.vnd_numerator, locale)} / ${amount(row.vnd_denominator, locale)}`;
}

function thresholdVnd(cents: number, numerator: string, denominator: string): string | null {
  try {
    const top = BigInt(cents) * BigInt(numerator);
    const bottom = BigInt(100) * BigInt(denominator);
    if (bottom <= BigInt(0)) return null;
    return ((top + bottom - BigInt(1)) / bottom).toString();
  } catch {
    return null;
  }
}

function stamp(local: string): string | null {
  const date = new Date(local);
  if (Number.isNaN(date.getTime())) return null;
  if (date.getTime() + 60_000 < Date.now()) return null;
  return date.getTime() < Date.now() ? new Date().toISOString() : toRfc3339(local);
}

function Pairs({ rows }: { rows: { label: string; current: string; next?: React.ReactNode }[] }) {
  const { t } = useI18n();
  return (
    <div className="overflow-x-auto">
      <table className="w-full text-sm">
        <thead>
          <tr className="border-b border-line">
            <th className={th} />
            <th className={`${th} text-right`}>{t("risk.current")}</th>
            {rows.some((row) => row.next) && <th className={th}>{t("risk.next")}</th>}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.label} className="border-b border-line last:border-0">
              <td className={td}>{row.label}</td>
              <td className={`${td} num text-right`}>{row.current}</td>
              {row.next !== undefined && <td className={td}>{row.next}</td>}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export default function RiskPage() {
  const { t, locale } = useI18n();
  const staff = typeof window === "undefined" ? null : loadStaff();
  const canLegal = hasRole(staff, "legal");
  const canMarket = hasRole(staff, "market");
  const canCompliance = hasRole(staff, "compliance");
  const [current, setCurrent] = useState<Current | null>(null);
  const [history, setHistory] = useState<History | null>(null);
  const [failed, setFailed] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [effective, setEffective] = useState(localInputValue());
  const [reason, setReason] = useState("");
  const [tab, setTab] = useState("overview");
  const [query, setQuery] = useState("");
  const [rowQuery, setRowQuery] = useState("");

  const [taxBps, setTaxBps] = useState("");
  const [taxRound, setTaxRound] = useState("down");
  const [deadline, setDeadline] = useState("");
  const [travel, setTravel] = useState("");
  const [fxNum, setFxNum] = useState("");
  const [fxDen, setFxDen] = useState("1");
  const [fxPending, setFxPending] = useState<DualPending | null>(null);
  const fxLocked = confirmingSeat(fxPending);
  const [markToken, setMarkToken] = useState("");
  const [markNum, setMarkNum] = useState("");
  const [markDen, setMarkDen] = useState("1");
  const [markPending, setMarkPending] = useState<DualPending | null>(null);
  const markLocked = confirmingSeat(markPending);
  const [surv, setSurv] = useState<Record<string, string>>({});
  const [survOn, setSurvOn] = useState(true);
  const [caps, setCaps] = useState({
    max_order_quote: "",
    max_open_orders: "",
    max_orders_per_minute: "",
    max_daily_loss_quote: "",
    price_band_bps: "",
    api_read_per_10s: "",
    api_trade_per_10s: "",
  });
  const [bots, setBots] = useState(false);
  const [circuitMarket, setCircuitMarket] = useState("");
  const [band, setBand] = useState("");
  const [windowSec, setWindowSec] = useState("");
  const [riskMarket, setRiskMarket] = useState("");
  const [slip, setSlip] = useState("");
  const [houseToken, setHouseToken] = useState("");
  const [houseOps, setHouseOps] = useState("");
  const [houseMax, setHouseMax] = useState("");
  const [policyToken, setPolicyToken] = useState("");
  const [policy, setPolicy] = useState({
    confirmations_credit: "3",
    confirmations_final: "6",
    dust_atoms: "0",
    min_withdrawal_atoms: "0",
    gas_atoms: "0",
    hot_per_tx: "0",
    hot_daily: "0",
    warm_per_tx: "0",
    warm_daily: "0",
    account_per_tx: "0",
    account_daily: "0",
    recon_tolerance_atoms: "0",
    address_pattern: "^sim1[0-9a-f]{32}$",
  });

  const load = useCallback(async () => {
    const [now, past] = await Promise.all([
      opsJson<Current>("/ops/parameters"),
      opsJson<History>("/ops/parameters/history"),
    ]);
    if (!now.ok) {
      setFailed(true);
      return;
    }
    setFailed(false);
    setCurrent(now.body);
    setHistory(past.ok ? past.body : {});
    if (now.body.tax) {
      setTaxBps(String(now.body.tax.withholding_bps));
      setTaxRound(now.body.tax.rounding);
    }
    if (now.body.complaints) setDeadline(String(now.body.complaints.deadline_days));
    if (now.body.travel_rule) setTravel(String(now.body.travel_rule.travel_rule_usd_cents));
    if (now.body.fx_rate) {
      setFxNum(now.body.fx_rate.vnd_per_usd_numerator);
      setFxDen(now.body.fx_rate.vnd_per_usd_denominator);
    }
    if (now.body.surveillance) {
      const row = now.body.surveillance;
      setSurvOn(row.enabled);
      const next: Record<string, string> = {};
      for (const field of SURV_FIELDS) next[field.key] = String(row[field.key]);
      setSurv(next);
    }
    if (now.body.risk_caps) {
      const row = now.body.risk_caps;
      setCaps({
        max_order_quote: row.max_order_quote,
        max_open_orders: String(row.max_open_orders),
        max_orders_per_minute: String(row.max_orders_per_minute),
        max_daily_loss_quote: row.max_daily_loss_quote,
        price_band_bps: String(row.price_band_bps),
        api_read_per_10s: String(row.api_read_per_10s),
        api_trade_per_10s: String(row.api_trade_per_10s),
      });
      setBots(row.user_bots_enabled);
    }
    const firstMarket =
      now.body.circuit_breakers?.[0]?.market_id ??
      now.body.market_risk?.[0]?.market_id ??
      now.body.markets?.[0]?.market_id ??
      "";
    setCircuitMarket((value) => value || firstMarket);
    setRiskMarket((value) => value || firstMarket);
    const circuit = now.body.circuit_breakers?.find((row) => row.market_id === firstMarket);
    if (circuit) {
      setBand((value) => value || String(circuit.band_bps));
      setWindowSec((value) => value || String(circuit.window_seconds));
    }
    const slipRow = now.body.market_risk?.find((row) => row.market_id === firstMarket);
    if (slipRow) setSlip((value) => value || String(slipRow.max_slippage_bps));
    const house = now.body.house_limits?.[0];
    if (house) {
      setHouseToken((value) => value || house.token);
      setHouseOps(String(house.orders_per_second));
      setHouseMax(house.max_atoms);
    }
    const asset = now.body.asset_policies?.[0];
    if (asset) {
      setPolicyToken((value) => value || asset.token);
      setPolicy((currentPolicy) => ({
        ...currentPolicy,
        confirmations_credit: String(asset.confirmations_credit),
        confirmations_final: String(asset.confirmations_final),
        dust_atoms: asset.dust_atoms,
        min_withdrawal_atoms: asset.min_withdrawal_atoms,
      }));
    }
    const firstToken =
      now.body.price_marks?.[0]?.token ?? now.body.tokens?.find((row) => row.ticker !== "VND")?.ticker ?? "";
    setMarkToken((value) => value || firstToken);
    const mark = now.body.price_marks?.find((row) => row.token === firstToken);
    if (mark) {
      setMarkNum((value) => value || mark.vnd_numerator);
      setMarkDen((value) => value || mark.vnd_denominator);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const next = new URLSearchParams(window.location.search).get("tab");
    if (next) setTab(next);
  }, []);

  useEffect(() => {
    if (!policyToken || policyToken === "VND") return;
    let stale = false;
    const timer = setTimeout(async () => {
      const { ok, body } = await opsJson<{ network?: string | null; settings?: Record<string, string> | null }>(
        `/ops/assets/${encodeURIComponent(policyToken)}/custody`
      );
      const settings = body.settings;
      if (stale || !ok || !settings || (body.network !== "bitcoin" && body.network !== "evm")) return;
      setPolicy((current) => {
        const next = { ...current };
        for (const key of Object.keys(next) as (keyof typeof next)[]) {
          if (settings[key] !== undefined) next[key] = settings[key];
        }
        return next;
      });
    }, 300);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [policyToken]);

  const takeFxPending = useCallback((pending: DualPending | null) => {
    setFxPending(pending);
    if (pending) setTab("fx_rate");
    const payload = pending?.payload;
    if (!payload) return;
    if (typeof payload.vnd_per_usd_numerator === "string") setFxNum(payload.vnd_per_usd_numerator);
    if (typeof payload.vnd_per_usd_denominator === "string") setFxDen(payload.vnd_per_usd_denominator);
    if (typeof payload.effective_at === "string") {
      const date = new Date(payload.effective_at);
      if (!Number.isNaN(date.getTime())) setEffective(localInputValue(date));
    }
  }, []);

  const takeMarkPending = useCallback((pending: DualPending | null) => {
    setMarkPending(pending);
    if (pending) setTab("price_marks");
    const payload = pending?.payload;
    if (!payload) return;
    if (typeof payload.token === "string") setMarkToken(payload.token);
    if (typeof payload.vnd_numerator === "string") setMarkNum(payload.vnd_numerator);
    if (typeof payload.vnd_denominator === "string") setMarkDen(payload.vnd_denominator);
    if (typeof payload.effective_at === "string") {
      const date = new Date(payload.effective_at);
      if (!Number.isNaN(date.getTime())) setEffective(localInputValue(date));
    }
  }, []);

  function ready(pending?: DualPending | null): string | null {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) {
        setNote(t(problem));
        return null;
      }
    }
    const at = stamp(effective);
    if (!at) {
      if (confirmingSeat(pending)) return "pending";
      setNote(t("risk.past"));
      return null;
    }
    return at;
  }

  async function send(path: string, body: Record<string, unknown>, pending?: DualPending | null) {
    const {
      ok,
      status,
      body: reply,
    } = await opsJson<{ code?: string }>(path, {
      method: "POST",
      body: JSON.stringify(dualBody(pending, body)),
    });
    setNote(
      dualMessage(
        ok,
        status,
        reply.code,
        t("action.recorded"),
        t("dual.wait"),
        t("kyc.self"),
        reply.code || t("kyc.forbidden")
      )
    );
    if (ok) {
      setReason("");
      setEffective(localInputValue());
      await load();
    }
  }

  const when = (value: string) => formatWhen(value, locale);
  const onOff = (value: boolean) => (value ? t("params.on") : t("params.off"));
  const markets = Array.from(
    new Set([
      ...(current?.markets ?? []).map((row) => row.market_id),
      ...(current?.circuit_breakers ?? []).map((row) => row.market_id),
      ...(current?.market_risk ?? []).map((row) => row.market_id),
    ])
  );
  const tokens = Array.from(
    new Set([
      ...(current?.tokens ?? []).map((row) => row.ticker),
      ...(current?.price_marks ?? []).map((row) => row.token),
      ...(current?.house_limits ?? []).map((row) => row.token),
      ...(current?.asset_policies ?? []).map((row) => row.token),
    ])
  );
  const groups = current
    ? (
        [
          "tax" in current
            ? {
                id: "tax",
                label: t("params.tax"),
                current: current.tax ? `${current.tax.withholding_bps} bps` : "—",
                when: current.tax ? when(current.tax.effective_at) : "—",
              }
            : null,
          "complaints" in current
            ? {
                id: "complaints",
                label: t("params.complaints"),
                current: current.complaints ? String(current.complaints.deadline_days) : "—",
                when: current.complaints ? when(current.complaints.effective_at) : "—",
              }
            : null,
          "surveillance" in current
            ? {
                id: "surveillance",
                label: t("params.surveillance"),
                current: current.surveillance ? onOff(current.surveillance.enabled) : "—",
                when: current.surveillance ? when(current.surveillance.effective_at) : "—",
              }
            : null,
          "fx_rate" in current
            ? {
                id: "fx_rate",
                label: t("params.fx"),
                current: current.fx_rate ? rateLabel(current.fx_rate, locale) : "—",
                when: current.fx_rate ? when(current.fx_rate.effective_at) : "—",
              }
            : null,
          "price_marks" in current
            ? {
                id: "price_marks",
                label: t("params.price"),
                current: `${(current.price_marks ?? []).length}/${(current.tokens ?? []).filter((row) => row.ticker !== "VND").length}`,
                when: current.price_marks?.[0] ? when(current.price_marks[0].effective_at) : "—",
              }
            : null,
          "travel_rule" in current
            ? {
                id: "travel_rule",
                label: t("params.travel"),
                current: current.travel_rule ? String(current.travel_rule.travel_rule_usd_cents) : "—",
                when: current.travel_rule ? when(current.travel_rule.effective_at) : "—",
              }
            : null,
          "risk_caps" in current
            ? {
                id: "risk_caps",
                label: t("params.risk"),
                current: current.risk_caps ? current.risk_caps.max_order_quote : "—",
                when: current.risk_caps?.effective_at ? when(current.risk_caps.effective_at) : "—",
              }
            : null,
          "circuit_breakers" in current
            ? {
                id: "circuit_breakers",
                label: t("risk.circuit"),
                current: String((current.circuit_breakers ?? []).length),
                when: current.circuit_breakers?.[0] ? when(current.circuit_breakers[0].effective_at) : "—",
              }
            : null,
          "market_risk" in current
            ? {
                id: "market_risk",
                label: t("risk.marketRisk"),
                current: String((current.market_risk ?? []).length),
                when: current.market_risk?.[0] ? when(current.market_risk[0].effective_at) : "—",
              }
            : null,
          "house_limits" in current
            ? {
                id: "house_limits",
                label: t("risk.house"),
                current: String((current.house_limits ?? []).length),
                when: current.house_limits?.[0] ? when(current.house_limits[0].effective_at) : "—",
              }
            : null,
          "asset_policies" in current
            ? {
                id: "asset_policies",
                label: t("risk.assets"),
                current: String((current.asset_policies ?? []).length),
                when: current.asset_policies?.[0] ? when(current.asset_policies[0].effective_at) : "—",
              }
            : null,
        ] as ({ id: string; label: string; current: string; when: string } | null)[]
      ).filter((row): row is { id: string; label: string; current: string; when: string } => row !== null)
    : [];
  const visibleGroups = groups.filter((row) => row.label.toLowerCase().includes(query.trim().toLowerCase()));
  const needle = rowQuery.trim().toUpperCase();

  return (
    <Shell roles={ROLES}>
      <PageHeader title={t("nav.risk")} hint={t("risk.lead")} />
      {failed && <p className="text-sm">{t("risk.failed")}</p>}
      {current && (
        <div className="space-y-4">
          <TabBar
            tabs={[
              { id: "overview", label: t("desk.overview") },
              ...groups.map((row) => ({ id: row.id, label: row.label })),
            ]}
            value={tab}
            onChange={setTab}
          />
          {tab === "overview" && (
            <section>
              <p className="mb-3 text-sm text-text-dim">{t("risk.overviewHint")}</p>
              <FilterBar>
                <FilterField label={t("desk.search")}>
                  <input className={fieldClass} value={query} onChange={(event) => setQuery(event.target.value)} />
                </FilterField>
              </FilterBar>
              <Panel>
                <table className="w-full text-sm">
                  <thead>
                    <tr className="border-b border-line">
                      <th className={th}>{t("desk.overview")}</th>
                      <th className={th}>{t("risk.current")}</th>
                      <th className={th}>{t("params.effective")}</th>
                      <th className={th} />
                    </tr>
                  </thead>
                  <tbody>
                    {visibleGroups.length === 0 && <EmptyRow colSpan={4}>{t("params.empty")}</EmptyRow>}
                    {visibleGroups.map((row) => (
                      <tr key={row.id} className="border-b border-line last:border-0">
                        <td className={td}>{row.label}</td>
                        <td className={`${td} num`}>{row.current}</td>
                        <td className={`${td} num text-text-dim`}>{row.when}</td>
                        <td className={td}>
                          <button type="button" className="text-sm text-brand" onClick={() => setTab(row.id)}>
                            {t("desk.open")}
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </Panel>
            </section>
          )}
          {tab === "tax" && "tax" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.tax")}</h2>
              <Panel className="space-y-3 p-4">
                {current.tax ? (
                  <Pairs
                    rows={[
                      {
                        label: t("params.tax.bps"),
                        current: String(current.tax.withholding_bps),
                        next: canLegal ? (
                          <input
                            className={fieldClass}
                            value={taxBps}
                            onChange={(event) => setTaxBps(event.target.value)}
                          />
                        ) : undefined,
                      },
                      {
                        label: t("params.tax.rounding"),
                        current: current.tax.rounding === "up" ? t("params.rounding.up") : t("params.rounding.down"),
                        next: canLegal ? (
                          <select
                            className={fieldClass}
                            value={taxRound}
                            onChange={(event) => setTaxRound(event.target.value)}
                          >
                            <option value="down">{t("params.rounding.down")}</option>
                            <option value="up">{t("params.rounding.up")}</option>
                          </select>
                        ) : undefined,
                      },
                      { label: t("params.effective"), current: when(current.tax.effective_at) },
                    ]}
                  />
                ) : (
                  <p className="text-sm text-text-dim">{t("params.empty")}</p>
                )}
                <HistoryTable
                  rows={(history?.tax ?? []).map((row) => [
                    String(row.withholding_bps),
                    row.rounding,
                    when(row.effective_at),
                  ])}
                  heads={[t("params.tax.bps"), t("params.tax.rounding"), t("params.effective")]}
                />
                {canLegal && (
                  <WriteDoor
                    dual
                    role="legal"
                    kind="param_tax"
                    target="venue"
                    reason={reason}
                    onReason={setReason}
                    effective={effective}
                    onEffective={setEffective}
                    disabled={!staff?.may_approve}
                    onConfirm={(pending) => {
                      const at = ready(pending);
                      if (!at) return;
                      void send(
                        "/ops/parameters/tax",
                        {
                          withholding_bps: Number(taxBps),
                          rounding: taxRound,
                          effective_at: at,
                          reason,
                        },
                        pending
                      );
                    }}
                  />
                )}
              </Panel>
            </section>
          )}

          {tab === "complaints" && "complaints" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.complaints")}</h2>
              <Panel className="space-y-3 p-4">
                {current.complaints ? (
                  <Pairs
                    rows={[
                      {
                        label: t("params.complaints.days"),
                        current: String(current.complaints.deadline_days),
                        next: canLegal ? (
                          <input
                            className={fieldClass}
                            value={deadline}
                            onChange={(event) => setDeadline(event.target.value)}
                          />
                        ) : undefined,
                      },
                      { label: t("params.effective"), current: when(current.complaints.effective_at) },
                    ]}
                  />
                ) : (
                  <p className="text-sm text-text-dim">{t("params.empty")}</p>
                )}
                <HistoryTable
                  rows={(history?.complaints ?? []).map((row) => [String(row.deadline_days), when(row.effective_at)])}
                  heads={[t("params.complaints.days"), t("params.effective")]}
                />
                {canLegal && (
                  <WriteDoor
                    role="legal"
                    reason={reason}
                    onReason={setReason}
                    effective={effective}
                    onEffective={setEffective}
                    disabled={!staff?.may_approve}
                    onConfirm={() => {
                      const at = ready();
                      if (!at) return;
                      void send("/ops/parameters/complaints", {
                        deadline_days: Number(deadline),
                        effective_at: at,
                        reason,
                      });
                    }}
                  />
                )}
              </Panel>
            </section>
          )}

          {tab === "surveillance" && "surveillance" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.surveillance")}</h2>
              <Panel className="space-y-3 p-4">
                {current.surveillance ? (
                  <Pairs
                    rows={[
                      {
                        label: t("params.surv.enabled"),
                        current: onOff(current.surveillance.enabled),
                        next: canCompliance ? (
                          <label className="flex items-center gap-2 text-sm">
                            <input
                              type="checkbox"
                              checked={survOn}
                              onChange={(event) => setSurvOn(event.target.checked)}
                            />
                            {t("params.surv.enabled")}
                          </label>
                        ) : undefined,
                      },
                      ...SURV_FIELDS.map((field) => ({
                        label: t(field.label),
                        current: String(current.surveillance?.[field.key] ?? ""),
                        next: canCompliance ? (
                          <input
                            className={fieldClass}
                            value={surv[field.key] ?? ""}
                            onChange={(event) => setSurv((value) => ({ ...value, [field.key]: event.target.value }))}
                          />
                        ) : undefined,
                      })),
                      { label: t("params.effective"), current: when(current.surveillance.effective_at) },
                    ]}
                  />
                ) : (
                  <p className="text-sm text-text-dim">{t("params.empty")}</p>
                )}
                <HistoryTable
                  rows={(history?.surveillance ?? []).map((row) => [
                    onOff(row.enabled),
                    String(row.cancel_min_count),
                    when(row.effective_at),
                  ])}
                  heads={[t("params.surv.enabled"), t("params.surv.cancelMin"), t("params.effective")]}
                />
                {canCompliance && (
                  <WriteDoor
                    dual
                    role="compliance"
                    kind="param_surveillance"
                    target="venue"
                    reason={reason}
                    onReason={setReason}
                    effective={effective}
                    onEffective={setEffective}
                    disabled={!staff?.may_approve}
                    onConfirm={(pending) => {
                      const at = ready(pending);
                      if (!at) return;
                      void send(
                        "/ops/parameters/surveillance",
                        {
                          enabled: survOn,
                          wash_window_seconds: Number(surv.wash_window_seconds),
                          cancel_window_seconds: Number(surv.cancel_window_seconds),
                          cancel_min_count: Number(surv.cancel_min_count),
                          cancel_ratio_bps: Number(surv.cancel_ratio_bps),
                          cancel_move_bps: Number(surv.cancel_move_bps),
                          push_window_seconds: Number(surv.push_window_seconds),
                          push_min_prints: Number(surv.push_min_prints),
                          push_max_print_quote: surv.push_max_print_quote,
                          push_band_bps: Number(surv.push_band_bps),
                          risky_window_seconds: Number(surv.risky_window_seconds),
                          shared_window_seconds: Number(surv.shared_window_seconds),
                          shared_min_accounts: Number(surv.shared_min_accounts),
                          pass_window_seconds: Number(surv.pass_window_seconds),
                          pass_near_bps: Number(surv.pass_near_bps),
                          scan_interval_seconds: Number(surv.scan_interval_seconds),
                          house_share_bps: Number(surv.house_share_bps),
                          house_window_seconds: Number(surv.house_window_seconds),
                          effective_at: at,
                          reason,
                        },
                        pending
                      );
                    }}
                  />
                )}
              </Panel>
            </section>
          )}

          {tab === "fx_rate" && "fx_rate" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.fx")}</h2>
              <Panel className="space-y-3 p-4">
                {current.fx_rate ? (
                  <Pairs
                    rows={[
                      {
                        label: t("params.fx.rate"),
                        current: rateLabel(current.fx_rate, locale),
                        next: canLegal ? (
                          <div className="flex gap-2">
                            <input
                              className={fieldClass}
                              value={fxNum}
                              readOnly={fxLocked}
                              onChange={(event) => setFxNum(event.target.value)}
                              aria-label={t("params.fx.num")}
                            />
                            <input
                              className={fieldClass}
                              value={fxDen}
                              readOnly={fxLocked}
                              onChange={(event) => setFxDen(event.target.value)}
                              aria-label={t("params.fx.den")}
                            />
                          </div>
                        ) : undefined,
                      },
                      {
                        label: t("params.fx.num"),
                        current: amount(current.fx_rate.vnd_per_usd_numerator, locale),
                      },
                      {
                        label: t("params.fx.den"),
                        current: amount(current.fx_rate.vnd_per_usd_denominator, locale),
                      },
                      ...(current.travel_rule
                        ? [
                            {
                              label: t("params.fx.threshold"),
                              current: amount(
                                thresholdVnd(
                                  current.travel_rule.travel_rule_usd_cents,
                                  current.fx_rate.vnd_per_usd_numerator,
                                  current.fx_rate.vnd_per_usd_denominator
                                ) ?? "",
                                locale
                              ),
                            },
                          ]
                        : []),
                      { label: t("params.effective"), current: when(current.fx_rate.effective_at) },
                    ]}
                  />
                ) : (
                  <>
                    <p className="text-sm text-text-dim">{t("params.empty")}</p>
                    {canLegal && (
                      <Pairs
                        rows={[
                          {
                            label: t("params.fx.num"),
                            current: "—",
                            next: (
                              <input
                                className={fieldClass}
                                value={fxNum}
                                readOnly={fxLocked}
                                onChange={(event) => setFxNum(event.target.value)}
                              />
                            ),
                          },
                          {
                            label: t("params.fx.den"),
                            current: "—",
                            next: (
                              <input
                                className={fieldClass}
                                value={fxDen}
                                readOnly={fxLocked}
                                onChange={(event) => setFxDen(event.target.value)}
                              />
                            ),
                          },
                        ]}
                      />
                    )}
                  </>
                )}
                <HistoryTable
                  rows={(history?.fx_rate ?? []).map((row) => [
                    rateLabel(row, locale),
                    amount(row.vnd_per_usd_numerator, locale),
                    amount(row.vnd_per_usd_denominator, locale),
                    when(row.effective_at),
                  ])}
                  heads={[t("params.fx.rate"), t("params.fx.num"), t("params.fx.den"), t("params.effective")]}
                />
                {canLegal && (
                  <WriteDoor
                    dual
                    role="legal"
                    kind="param_fx_rate"
                    target="venue"
                    reason={reason}
                    onReason={setReason}
                    effective={effective}
                    onEffective={setEffective}
                    onPending={takeFxPending}
                    disabled={!staff?.may_approve}
                    onConfirm={(pending) => {
                      const at = ready(pending);
                      if (!at) return;
                      void send(
                        "/ops/parameters/fx-rate",
                        {
                          vnd_per_usd_numerator: fxNum,
                          vnd_per_usd_denominator: fxDen,
                          effective_at: at,
                          reason,
                        },
                        pending
                      );
                    }}
                  />
                )}
              </Panel>
            </section>
          )}

          {tab === "price_marks" && "price_marks" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.price")}</h2>
              <Panel className="space-y-3 p-4">
                <FilterBar>
                  <FilterField label={t("list.search")}>
                    <input
                      className={fieldClass}
                      value={rowQuery}
                      onChange={(event) => setRowQuery(event.target.value.toUpperCase())}
                    />
                  </FilterField>
                </FilterBar>
                <table className="w-full text-sm">
                  <thead>
                    <tr className="border-b border-line">
                      <th className={th}>{t("assets.ticker")}</th>
                      <th className={th}>{t("params.price.rate")}</th>
                      <th className={th}>{t("params.effective")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(current.tokens ?? [])
                      .filter((row) => row.ticker !== "VND" && (!needle || row.ticker.includes(needle)))
                      .map((token) => {
                        const mark = (current.price_marks ?? []).find((row) => row.token === token.ticker);
                        return (
                          <tr
                            key={token.ticker}
                            className="cursor-pointer border-b border-line last:border-0"
                            onClick={() => {
                              setMarkToken(token.ticker);
                              if (mark) {
                                setMarkNum(mark.vnd_numerator);
                                setMarkDen(mark.vnd_denominator);
                              }
                            }}
                          >
                            <td className={td}>{token.ticker}</td>
                            <td className={`${td} num`}>
                              {mark ? markLabel(mark, locale) : t("params.price.missing")}
                            </td>
                            <td className={`${td} num text-text-dim`}>{mark ? when(mark.effective_at) : "—"}</td>
                          </tr>
                        );
                      })}
                  </tbody>
                </table>
                <HistoryTable
                  rows={(history?.price_marks ?? [])
                    .filter((row) => !needle || row.token.includes(needle))
                    .map((row) => [
                      row.token,
                      markLabel(row, locale),
                      amount(row.vnd_numerator, locale),
                      amount(row.vnd_denominator, locale),
                      when(row.effective_at),
                      row.created_by ? shortId(row.created_by) : "—",
                    ])}
                  heads={[
                    t("assets.ticker"),
                    t("params.price.rate"),
                    t("params.price.num"),
                    t("params.price.den"),
                    t("params.effective"),
                    t("risk.actor"),
                  ]}
                />
                {canLegal && (
                  <>
                    <Pairs
                      rows={[
                        {
                          label: t("assets.ticker"),
                          current: markToken || "—",
                          next: (
                            <select
                              className={fieldClass}
                              value={markToken}
                              disabled={markLocked}
                              onChange={(event) => setMarkToken(event.target.value)}
                            >
                              {tokens
                                .filter((token) => token !== "VND")
                                .map((token) => (
                                  <option key={token} value={token}>
                                    {token}
                                  </option>
                                ))}
                            </select>
                          ),
                        },
                        {
                          label: t("params.price.num"),
                          current:
                            (current.price_marks ?? []).find((row) => row.token === markToken)?.vnd_numerator ?? "—",
                          next: (
                            <input
                              className={fieldClass}
                              value={markNum}
                              readOnly={markLocked}
                              onChange={(event) => setMarkNum(event.target.value)}
                            />
                          ),
                        },
                        {
                          label: t("params.price.den"),
                          current:
                            (current.price_marks ?? []).find((row) => row.token === markToken)?.vnd_denominator ?? "—",
                          next: (
                            <input
                              className={fieldClass}
                              value={markDen}
                              readOnly={markLocked}
                              onChange={(event) => setMarkDen(event.target.value)}
                            />
                          ),
                        },
                      ]}
                    />
                    <WriteDoor
                      dual
                      role="legal"
                      kind="param_price_mark"
                      target={markToken}
                      reason={reason}
                      onReason={setReason}
                      effective={effective}
                      onEffective={setEffective}
                      onPending={takeMarkPending}
                      disabled={!staff?.may_approve || !markToken}
                      onConfirm={(pending) => {
                        const at = ready(pending);
                        if (!at) return;
                        void send(
                          "/ops/parameters/price-mark",
                          {
                            token: markToken,
                            vnd_numerator: markNum,
                            vnd_denominator: markDen,
                            effective_at: at,
                            reason,
                          },
                          pending
                        );
                      }}
                    />
                  </>
                )}
              </Panel>
            </section>
          )}

          {tab === "travel_rule" && "travel_rule" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.travel")}</h2>
              <Panel className="space-y-3 p-4">
                {current.travel_rule ? (
                  <Pairs
                    rows={[
                      {
                        label: t("params.travel.cents"),
                        current: amount(current.travel_rule.travel_rule_usd_cents, locale),
                        next: canCompliance ? (
                          <input
                            className={fieldClass}
                            value={travel}
                            onChange={(event) => setTravel(event.target.value)}
                          />
                        ) : undefined,
                      },
                      { label: t("params.effective"), current: when(current.travel_rule.effective_at) },
                    ]}
                  />
                ) : (
                  <p className="text-sm text-text-dim">{t("params.empty")}</p>
                )}
                <HistoryTable
                  rows={(history?.travel_rule ?? []).map((row) => [
                    String(row.travel_rule_usd_cents),
                    when(row.effective_at),
                  ])}
                  heads={[t("params.travel.cents"), t("params.effective")]}
                />
                {canCompliance && (
                  <WriteDoor
                    dual
                    role="compliance"
                    kind="param_compliance"
                    target="venue"
                    reason={reason}
                    onReason={setReason}
                    effective={effective}
                    onEffective={setEffective}
                    disabled={!staff?.may_approve}
                    onConfirm={(pending) => {
                      const at = ready(pending);
                      if (!at) return;
                      void send(
                        "/ops/parameters/compliance",
                        {
                          travel_rule_usd_cents: Number(travel),
                          effective_at: at,
                          reason,
                        },
                        pending
                      );
                    }}
                  />
                )}
              </Panel>
            </section>
          )}

          {tab === "risk_caps" && "risk_caps" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.risk")}</h2>
              <Panel className="space-y-3 p-4">
                {current.risk_caps ? (
                  <Pairs
                    rows={[
                      {
                        label: t("params.risk.order"),
                        current: amount(current.risk_caps.max_order_quote, locale),
                        next: canMarket ? (
                          <input
                            className={fieldClass}
                            value={caps.max_order_quote}
                            onChange={(event) =>
                              setCaps((value) => ({ ...value, max_order_quote: event.target.value }))
                            }
                          />
                        ) : undefined,
                      },
                      {
                        label: t("params.risk.open"),
                        current: amount(current.risk_caps.max_open_orders, locale),
                        next: canMarket ? (
                          <input
                            className={fieldClass}
                            value={caps.max_open_orders}
                            onChange={(event) =>
                              setCaps((value) => ({ ...value, max_open_orders: event.target.value }))
                            }
                          />
                        ) : undefined,
                      },
                      {
                        label: t("params.risk.perMinute"),
                        current: amount(current.risk_caps.max_orders_per_minute, locale),
                        next: canMarket ? (
                          <input
                            className={fieldClass}
                            value={caps.max_orders_per_minute}
                            onChange={(event) =>
                              setCaps((value) => ({ ...value, max_orders_per_minute: event.target.value }))
                            }
                          />
                        ) : undefined,
                      },
                      {
                        label: t("params.risk.dailyLoss"),
                        current: amount(current.risk_caps.max_daily_loss_quote, locale),
                        next: canMarket ? (
                          <input
                            className={fieldClass}
                            value={caps.max_daily_loss_quote}
                            onChange={(event) =>
                              setCaps((value) => ({ ...value, max_daily_loss_quote: event.target.value }))
                            }
                          />
                        ) : undefined,
                      },
                      {
                        label: t("params.risk.band"),
                        current: String(current.risk_caps.price_band_bps),
                        next: canMarket ? (
                          <input
                            className={fieldClass}
                            value={caps.price_band_bps}
                            onChange={(event) => setCaps((value) => ({ ...value, price_band_bps: event.target.value }))}
                          />
                        ) : undefined,
                      },
                      {
                        label: t("params.risk.apiRead"),
                        current: amount(current.risk_caps.api_read_per_10s, locale),
                        next: canMarket ? (
                          <input
                            className={fieldClass}
                            value={caps.api_read_per_10s}
                            onChange={(event) =>
                              setCaps((value) => ({ ...value, api_read_per_10s: event.target.value }))
                            }
                          />
                        ) : undefined,
                      },
                      {
                        label: t("params.risk.apiTrade"),
                        current: amount(current.risk_caps.api_trade_per_10s, locale),
                        next: canMarket ? (
                          <input
                            className={fieldClass}
                            value={caps.api_trade_per_10s}
                            onChange={(event) =>
                              setCaps((value) => ({ ...value, api_trade_per_10s: event.target.value }))
                            }
                          />
                        ) : undefined,
                      },
                      { label: t("params.risk.bots"), current: onOff(current.risk_caps.user_bots_enabled) },
                      {
                        label: t("params.effective"),
                        current: current.risk_caps.effective_at ? when(current.risk_caps.effective_at) : "—",
                      },
                    ]}
                  />
                ) : (
                  <p className="text-sm text-text-dim">{t("params.empty")}</p>
                )}
                <HistoryTable
                  rows={(history?.risk_caps ?? []).map((row) => [
                    row.max_order_quote,
                    String(row.max_open_orders),
                    when(row.effective_at ?? ""),
                    row.actor_a ? shortId(row.actor_a) : "—",
                    row.reason ?? "—",
                  ])}
                  heads={[
                    t("params.risk.order"),
                    t("params.risk.open"),
                    t("params.effective"),
                    t("risk.actor"),
                    t("risk.reason"),
                  ]}
                />
                {(canMarket || hasRole(staff, "reconciliation")) && (
                  <>
                    <WriteDoor
                      dual
                      role="market"
                      kind="param_risk_caps"
                      target="venue"
                      reason={reason}
                      onReason={setReason}
                      effective={effective}
                      onEffective={setEffective}
                      disabled={!staff?.may_approve}
                      onConfirm={(pending) => {
                        const at = ready(pending);
                        if (!at) return;
                        void send(
                          "/ops/parameters/risk-caps",
                          {
                            max_order_quote: caps.max_order_quote,
                            max_open_orders: Number(caps.max_open_orders),
                            max_orders_per_minute: Number(caps.max_orders_per_minute),
                            max_daily_loss_quote: caps.max_daily_loss_quote,
                            price_band_bps: Number(caps.price_band_bps),
                            api_read_per_10s: Number(caps.api_read_per_10s),
                            api_trade_per_10s: Number(caps.api_trade_per_10s),
                            effective_at: at,
                            reason,
                          },
                          pending
                        );
                      }}
                    />
                    <label className="flex items-center gap-2 text-sm">
                      <input type="checkbox" checked={bots} onChange={(event) => setBots(event.target.checked)} />
                      {bots ? t("risk.botsOn") : t("risk.botsOff")}
                    </label>
                    <DualBlock
                      role="market"
                      kind="param_user_bots"
                      target="venue"
                      reason={reason}
                      onReason={setReason}
                      needReason
                      confirmLabel={t("risk.insert")}
                      disabled={!staff?.may_approve}
                      onConfirm={(pending) => {
                        if (!confirmingSeat(pending)) {
                          const problem = reasonError(reason);
                          if (problem) return setNote(t(problem));
                        }
                        void send("/ops/parameters/user-bots", { enabled: bots, reason }, pending);
                      }}
                    />
                  </>
                )}
              </Panel>
            </section>
          )}

          {tab === "circuit_breakers" && "circuit_breakers" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("risk.circuit")}</h2>
              <Panel className="space-y-3 p-4">
                <HistoryTable
                  rows={(history?.circuit_breakers ?? []).map((row) => [
                    row.market_id,
                    String(row.band_bps),
                    String(row.window_seconds),
                    when(row.effective_at),
                    row.created_by ? shortId(row.created_by) : "—",
                  ])}
                  heads={[
                    t("params.col.market"),
                    t("risk.circuit.band"),
                    t("risk.circuit.window"),
                    t("params.effective"),
                    t("risk.actor"),
                  ]}
                />
                {canMarket && (
                  <>
                    <div className="grid gap-2 sm:grid-cols-3">
                      <label className="text-xs text-text-dim">
                        {t("params.col.market")}
                        <select
                          className={cn(fieldClass, "mt-1")}
                          value={circuitMarket}
                          onChange={(event) => {
                            const id = event.target.value;
                            setCircuitMarket(id);
                            const row = current.circuit_breakers?.find((item) => item.market_id === id);
                            if (row) {
                              setBand(String(row.band_bps));
                              setWindowSec(String(row.window_seconds));
                            }
                          }}
                        >
                          <option value="">{t("params.col.market")}</option>
                          {markets.map((id) => (
                            <option key={id} value={id}>
                              {id}
                            </option>
                          ))}
                        </select>
                      </label>
                      <label className="text-xs text-text-dim">
                        {t("risk.circuit.band")} · {t("risk.current")}{" "}
                        {current.circuit_breakers?.find((row) => row.market_id === circuitMarket)?.band_bps ?? "—"}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={band}
                          onChange={(event) => setBand(event.target.value)}
                        />
                      </label>
                      <label className="text-xs text-text-dim">
                        {t("risk.circuit.window")} · {t("risk.current")}{" "}
                        {current.circuit_breakers?.find((row) => row.market_id === circuitMarket)?.window_seconds ??
                          "—"}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={windowSec}
                          onChange={(event) => setWindowSec(event.target.value)}
                        />
                      </label>
                    </div>
                    <WriteDoor
                      role="market"
                      reason={reason}
                      onReason={setReason}
                      effective={effective}
                      onEffective={setEffective}
                      disabled={!staff?.may_approve || !circuitMarket}
                      onConfirm={() => {
                        const at = ready();
                        if (!at) return;
                        void send("/ops/parameters/circuit", {
                          market_id: circuitMarket,
                          band_bps: Number(band),
                          window_seconds: Number(windowSec),
                          effective_at: at,
                          reason,
                        });
                      }}
                    />
                  </>
                )}
              </Panel>
            </section>
          )}

          {tab === "market_risk" && "market_risk" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("risk.marketRisk")}</h2>
              <Panel className="space-y-3 p-4">
                <HistoryTable
                  rows={(history?.market_risk ?? []).map((row) => [
                    row.market_id,
                    String(row.max_slippage_bps),
                    when(row.effective_at),
                    row.created_by ? shortId(row.created_by) : "—",
                  ])}
                  heads={[t("params.col.market"), t("params.col.slip"), t("params.effective"), t("risk.actor")]}
                />
                {canMarket && (
                  <>
                    <div className="grid gap-2 sm:grid-cols-2">
                      <label className="text-xs text-text-dim">
                        {t("params.col.market")}
                        <select
                          className={cn(fieldClass, "mt-1")}
                          value={riskMarket}
                          onChange={(event) => {
                            const id = event.target.value;
                            setRiskMarket(id);
                            const row = current.market_risk?.find((item) => item.market_id === id);
                            if (row) setSlip(String(row.max_slippage_bps));
                          }}
                        >
                          <option value="">{t("params.col.market")}</option>
                          {markets.map((id) => (
                            <option key={id} value={id}>
                              {id}
                            </option>
                          ))}
                        </select>
                      </label>
                      <label className="text-xs text-text-dim">
                        {t("params.col.slip")} · {t("risk.current")}{" "}
                        {current.market_risk?.find((row) => row.market_id === riskMarket)?.max_slippage_bps ?? "—"}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={slip}
                          onChange={(event) => setSlip(event.target.value)}
                        />
                      </label>
                    </div>
                    <WriteDoor
                      role="market"
                      reason={reason}
                      onReason={setReason}
                      effective={effective}
                      onEffective={setEffective}
                      disabled={!staff?.may_approve || !riskMarket}
                      onConfirm={() => {
                        const at = ready();
                        if (!at) return;
                        void send("/ops/parameters/market-risk", {
                          market_id: riskMarket,
                          max_slippage_bps: Number(slip),
                          effective_at: at,
                          reason,
                        });
                      }}
                    />
                  </>
                )}
              </Panel>
            </section>
          )}

          {tab === "house_limits" && "house_limits" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("risk.house")}</h2>
              <Panel className="space-y-3 p-4">
                <HistoryTable
                  rows={(history?.house_limits ?? []).map((row) => [
                    row.token,
                    String(row.orders_per_second),
                    row.max_atoms,
                    when(row.effective_at),
                    row.actor_a ? shortId(row.actor_a) : "—",
                  ])}
                  heads={[
                    t("assets.ticker"),
                    t("risk.house.ops"),
                    t("risk.house.max"),
                    t("params.effective"),
                    t("risk.actor"),
                  ]}
                />
                {(canMarket || hasRole(staff, "reconciliation")) && (
                  <>
                    <div className="grid gap-2 sm:grid-cols-3">
                      <label className="text-xs text-text-dim">
                        {t("assets.ticker")}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={houseToken}
                          onChange={(event) => setHouseToken(event.target.value.toUpperCase())}
                          list="risk-tokens"
                        />
                      </label>
                      <label className="text-xs text-text-dim">
                        {t("risk.house.ops")} · {t("risk.current")}{" "}
                        {current.house_limits?.find((row) => row.token === houseToken)?.orders_per_second ?? "—"}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={houseOps}
                          onChange={(event) => setHouseOps(event.target.value)}
                        />
                      </label>
                      <label className="text-xs text-text-dim">
                        {t("risk.house.max")} · {t("risk.current")}{" "}
                        {current.house_limits?.find((row) => row.token === houseToken)?.max_atoms ?? "—"}
                        <input
                          className={cn(fieldClass, "mt-1")}
                          value={houseMax}
                          onChange={(event) => setHouseMax(event.target.value)}
                        />
                      </label>
                    </div>
                    <WriteDoor
                      dual
                      role="market"
                      peerRole="reconciliation"
                      kind="param_house_limits"
                      target={houseToken}
                      reason={reason}
                      onReason={setReason}
                      effective={effective}
                      onEffective={setEffective}
                      disabled={!staff?.may_approve || !houseToken}
                      onConfirm={(pending) => {
                        const at = ready(pending);
                        if (!at) return;
                        void send(
                          "/ops/parameters/house-limits",
                          {
                            token: houseToken,
                            orders_per_second: Number(houseOps),
                            max_atoms: houseMax,
                            effective_at: at,
                            reason,
                          },
                          pending
                        );
                      }}
                    />
                  </>
                )}
              </Panel>
            </section>
          )}

          {tab === "asset_policies" && "asset_policies" in current && (
            <section>
              <h2 className="mb-2 text-sm">{t("risk.assets")}</h2>
              <Panel className="space-y-3 p-4">
                <HistoryTable
                  rows={(history?.asset_policies ?? []).map((row) => [
                    row.token,
                    String(row.confirmations_credit),
                    row.dust_atoms,
                    when(row.effective_at),
                    row.created_by ? shortId(row.created_by) : "—",
                  ])}
                  heads={[
                    t("assets.ticker"),
                    t("assets.confirmCredit"),
                    t("assets.dust"),
                    t("params.effective"),
                    t("risk.actor"),
                  ]}
                />
                {(canMarket || hasRole(staff, "reconciliation")) && (
                  <>
                    <label className="text-xs text-text-dim">
                      {t("assets.ticker")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        value={policyToken}
                        onChange={(event) => setPolicyToken(event.target.value.toUpperCase())}
                        list="risk-tokens"
                      />
                    </label>
                    <div className="grid gap-2 sm:grid-cols-2">
                      {(
                        [
                          ["confirmations_credit", "assets.confirmCredit"],
                          ["confirmations_final", "assets.confirmFinal"],
                          ["dust_atoms", "assets.dust"],
                          ["min_withdrawal_atoms", "assets.minWd"],
                          ["gas_atoms", "assets.gas"],
                          ["hot_per_tx", "assets.hotTx"],
                          ["hot_daily", "assets.hotDaily"],
                          ["warm_per_tx", "assets.warmTx"],
                          ["warm_daily", "assets.warmDaily"],
                          ["account_per_tx", "assets.acctTx"],
                          ["account_daily", "assets.acctDaily"],
                          ["recon_tolerance_atoms", "assets.tolerance"],
                          ["address_pattern", "assets.pattern"],
                        ] as const
                      ).map(([key, label]) => (
                        <label key={key} className="text-xs text-text-dim">
                          {t(label)}
                          <input
                            className={cn(fieldClass, "mt-1")}
                            value={policy[key]}
                            onChange={(event) => setPolicy((value) => ({ ...value, [key]: event.target.value }))}
                          />
                        </label>
                      ))}
                    </div>
                    <WriteDoor
                      dual
                      role="market"
                      peerRole="reconciliation"
                      kind="asset_policy"
                      target={policyToken}
                      reason={reason}
                      onReason={setReason}
                      effective={effective}
                      onEffective={setEffective}
                      disabled={!staff?.may_approve || !policyToken}
                      onConfirm={(pending) => {
                        const at = ready(pending);
                        if (!at) return;
                        void send(
                          "/ops/assets/policies",
                          {
                            token: policyToken,
                            ...policy,
                            confirmations_credit: Number(policy.confirmations_credit),
                            confirmations_final: Number(policy.confirmations_final),
                            opening: false,
                            effective_at: at,
                            reason,
                          },
                          pending
                        );
                      }}
                    />
                  </>
                )}
              </Panel>
            </section>
          )}
          <datalist id="risk-tokens">
            {tokens.map((token) => (
              <option key={token} value={token} />
            ))}
          </datalist>
        </div>
      )}
      <Toast text={note} />
    </Shell>
  );
}

function HistoryTable({ heads, rows }: { heads: string[]; rows: string[][] }) {
  const { t } = useI18n();
  return (
    <div>
      <p className="mb-2 text-sm font-medium">{t("risk.history")}</p>
      <table className="w-full text-sm">
        <thead>
          <tr className="border-b border-line">
            {heads.map((head) => (
              <th key={head} className={th}>
                {head}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.length === 0 && <EmptyRow colSpan={heads.length}>{t("params.empty")}</EmptyRow>}
          {rows.map((row, index) => (
            <tr key={`${row.join("-")}-${index}`} className="border-b border-line last:border-0">
              {row.map((cell, cellIndex) => (
                <td key={`${cell}-${cellIndex}`} className={`${td} num`}>
                  {cell}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function WriteDoor({
  dual = false,
  role,
  peerRole,
  kind,
  target,
  reason,
  onReason,
  effective,
  onEffective,
  onPending,
  disabled,
  onConfirm,
}: {
  dual?: boolean;
  role: string;
  peerRole?: string;
  kind?: string;
  target?: string;
  reason: string;
  onReason: (value: string) => void;
  effective: string;
  onEffective: (value: string) => void;
  onPending?: (pending: DualPending | null) => void;
  disabled?: boolean;
  onConfirm: (pending: DualPending | null) => void;
}) {
  const { t } = useI18n();
  return (
    <div className="space-y-3">
      <label className="block text-xs text-text-dim">
        {t("params.effective")}
        <input
          className={cn(fieldClass, "mt-1")}
          type="datetime-local"
          value={effective}
          onChange={(event) => onEffective(event.target.value)}
        />
      </label>
      {dual ? (
        <DualBlock
          role={role}
          peerRole={peerRole}
          kind={kind ?? ""}
          target={target ?? ""}
          reason={reason}
          onReason={onReason}
          onPending={onPending}
          needReason
          confirmLabel={t("risk.insert")}
          disabled={disabled}
          onConfirm={onConfirm}
        />
      ) : (
        <>
          <ReasonBox value={reason} onChange={onReason} />
          <Button type="button" disabled={disabled} onClick={() => onConfirm(null)}>
            {t("risk.insert")}
          </Button>
        </>
      )}
    </div>
  );
}
