"use client";

import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DualBlock, Toast } from "@/components/desk";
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
type Current = {
  tax?: Tax | null;
  complaints?: Complaints | null;
  surveillance?: Surveillance | null;
  travel_rule?: Travel | null;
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

  const [taxBps, setTaxBps] = useState("");
  const [taxRound, setTaxRound] = useState("down");
  const [deadline, setDeadline] = useState("");
  const [travel, setTravel] = useState("");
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
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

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
      ...(current?.house_limits ?? []).map((row) => row.token),
      ...(current?.asset_policies ?? []).map((row) => row.token),
    ])
  );

  return (
    <Shell roles={ROLES}>
      <PageHeader title={t("nav.risk")} hint={t("risk.lead")} />
      {failed && <p className="text-sm">{t("risk.failed")}</p>}
      {current && (
        <div className="space-y-4">
          {"tax" in current && (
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

          {"complaints" in current && (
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

          {"surveillance" in current && (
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

          {"travel_rule" in current && (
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

          {"risk_caps" in current && (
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

          {"circuit_breakers" in current && (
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

          {"market_risk" in current && (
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

          {"house_limits" in current && (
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

          {"asset_policies" in current && (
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
