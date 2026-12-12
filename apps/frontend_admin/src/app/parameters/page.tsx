"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { EmptyRow, PageHeader, Panel, StatusBadge, td, th } from "@/components/ui";
import { opsFetch } from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { useI18n, type Key } from "@/lib/i18n";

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
};
type MarketRow = {
  market_id: string;
  tick_size: string;
  lot_size: string;
  min_size: string;
  max_slippage_bps: number;
  status: string;
};
type Body = {
  tax?: Tax | null;
  complaints?: Complaints | null;
  surveillance?: Surveillance | null;
  travel_rule?: Travel | null;
  risk_caps?: RiskCaps | null;
  markets?: MarketRow[];
};

const ROLES = ["legal", "reconciliation", "support", "compliance", "market"];

function amount(value: string | number, locale: string): string {
  try {
    return new Intl.NumberFormat(locale === "vi" ? "vi-VN" : "en-US").format(BigInt(value));
  } catch {
    return String(value);
  }
}

function Pairs({ rows }: { rows: { label: string; value: string }[] }) {
  return (
    <dl className="grid gap-x-6 gap-y-3 p-4 sm:grid-cols-2">
      {rows.map((row) => (
        <div key={row.label} className="flex items-baseline justify-between gap-3">
          <dt className="text-xs text-text-dim">{row.label}</dt>
          <dd className="text-right font-mono text-sm tabular-nums">{row.value}</dd>
        </div>
      ))}
    </dl>
  );
}

export default function ParametersPage() {
  const { t, locale } = useI18n();
  const [body, setBody] = useState<Body | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    opsFetch("/ops/parameters")
      .then(async (response) => {
        if (!response.ok) throw new Error("parameters");
        setBody((await response.json()) as Body);
      })
      .catch(() => setFailed(true));
  }, []);

  const when = (value: string) => formatWhen(value, locale);
  const onOff = (value: boolean) => (value ? t("params.on") : t("params.off"));

  return (
    <Shell roles={ROLES}>
      <PageHeader title={t("nav.parameters")} hint={t("params.lead")} />
      {failed && <p className="text-sm">{t("params.failed")}</p>}
      {body && (
        <div className="space-y-4">
          {"tax" in body && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.tax")}</h2>
              <Panel>
                {body.tax ? (
                  <Pairs
                    rows={[
                      { label: t("params.tax.bps"), value: String(body.tax.withholding_bps) },
                      {
                        label: t("params.tax.rounding"),
                        value: body.tax.rounding === "up" ? t("params.rounding.up") : t("params.rounding.down"),
                      },
                      { label: t("params.effective"), value: when(body.tax.effective_at) },
                    ]}
                  />
                ) : (
                  <p className="px-4 py-6 text-sm text-text-dim">{t("params.empty")}</p>
                )}
              </Panel>
            </section>
          )}
          {"complaints" in body && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.complaints")}</h2>
              <Panel>
                {body.complaints ? (
                  <Pairs
                    rows={[
                      { label: t("params.complaints.days"), value: String(body.complaints.deadline_days) },
                      { label: t("params.effective"), value: when(body.complaints.effective_at) },
                    ]}
                  />
                ) : (
                  <p className="px-4 py-6 text-sm text-text-dim">{t("params.empty")}</p>
                )}
              </Panel>
            </section>
          )}
          {"surveillance" in body && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.surveillance")}</h2>
              <Panel>
                {body.surveillance ? (
                  <Pairs rows={surveillanceRows(body.surveillance, t, onOff, when)} />
                ) : (
                  <p className="px-4 py-6 text-sm text-text-dim">{t("params.empty")}</p>
                )}
              </Panel>
            </section>
          )}
          {"travel_rule" in body && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.travel")}</h2>
              <Panel>
                {body.travel_rule ? (
                  <Pairs
                    rows={[
                      { label: t("params.travel.cents"), value: amount(body.travel_rule.travel_rule_usd_cents, locale) },
                      { label: t("params.effective"), value: when(body.travel_rule.effective_at) },
                    ]}
                  />
                ) : (
                  <p className="px-4 py-6 text-sm text-text-dim">{t("params.empty")}</p>
                )}
              </Panel>
            </section>
          )}
          {"risk_caps" in body && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.risk")}</h2>
              <Panel>
                {body.risk_caps ? (
                  <Pairs
                    rows={[
                      { label: t("params.risk.order"), value: amount(body.risk_caps.max_order_quote, locale) },
                      { label: t("params.risk.open"), value: amount(body.risk_caps.max_open_orders, locale) },
                      { label: t("params.risk.perMinute"), value: amount(body.risk_caps.max_orders_per_minute, locale) },
                      { label: t("params.risk.dailyLoss"), value: amount(body.risk_caps.max_daily_loss_quote, locale) },
                      { label: t("params.risk.band"), value: String(body.risk_caps.price_band_bps) },
                      { label: t("params.risk.apiRead"), value: amount(body.risk_caps.api_read_per_10s, locale) },
                      { label: t("params.risk.apiTrade"), value: amount(body.risk_caps.api_trade_per_10s, locale) },
                      { label: t("params.risk.bots"), value: onOff(body.risk_caps.user_bots_enabled) },
                    ]}
                  />
                ) : (
                  <p className="px-4 py-6 text-sm text-text-dim">{t("params.empty")}</p>
                )}
              </Panel>
            </section>
          )}
          {body.markets && (
            <section>
              <h2 className="mb-2 text-sm">{t("params.markets")}</h2>
              <Panel>
                <table className="w-full text-sm">
                  <thead>
                    <tr className="border-b border-line">
                      <th className={th}>{t("params.col.market")}</th>
                      <th className={`${th} text-right`}>{t("params.col.tick")}</th>
                      <th className={`${th} text-right`}>{t("params.col.lot")}</th>
                      <th className={`${th} text-right`}>{t("params.col.min")}</th>
                      <th className={`${th} text-right`}>{t("params.col.slip")}</th>
                      <th className={th}>{t("markets.col.status")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {body.markets.length === 0 && <EmptyRow colSpan={6}>{t("markets.empty")}</EmptyRow>}
                    {body.markets.map((row) => (
                      <tr key={row.market_id} className="border-b border-line last:border-0">
                        <td className={`${td} num`}>{row.market_id}</td>
                        <td className={`${td} num text-right`}>{amount(row.tick_size, locale)}</td>
                        <td className={`${td} num text-right`}>{amount(row.lot_size, locale)}</td>
                        <td className={`${td} num text-right`}>{amount(row.min_size, locale)}</td>
                        <td className={`${td} num text-right`}>{row.max_slippage_bps}</td>
                        <td className={td}>
                          <StatusBadge code={row.status} empty="markets.empty" />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </Panel>
            </section>
          )}
        </div>
      )}
    </Shell>
  );
}

function surveillanceRows(
  row: Surveillance,
  t: (key: Key) => string,
  onOff: (value: boolean) => string,
  when: (value: string) => string
): { label: string; value: string }[] {
  return [
    { label: t("params.surv.enabled"), value: onOff(row.enabled) },
    { label: t("params.surv.wash"), value: String(row.wash_window_seconds) },
    { label: t("params.surv.cancelWindow"), value: String(row.cancel_window_seconds) },
    { label: t("params.surv.cancelMin"), value: String(row.cancel_min_count) },
    { label: t("params.surv.cancelRatio"), value: String(row.cancel_ratio_bps) },
    { label: t("params.surv.cancelMove"), value: String(row.cancel_move_bps) },
    { label: t("params.surv.pushWindow"), value: String(row.push_window_seconds) },
    { label: t("params.surv.pushPrints"), value: String(row.push_min_prints) },
    { label: t("params.surv.pushQuote"), value: row.push_max_print_quote },
    { label: t("params.surv.pushBand"), value: String(row.push_band_bps) },
    { label: t("params.surv.risky"), value: String(row.risky_window_seconds) },
    { label: t("params.surv.sharedWindow"), value: String(row.shared_window_seconds) },
    { label: t("params.surv.sharedAccounts"), value: String(row.shared_min_accounts) },
    { label: t("params.surv.passWindow"), value: String(row.pass_window_seconds) },
    { label: t("params.surv.passNear"), value: String(row.pass_near_bps) },
    { label: t("params.surv.scan"), value: String(row.scan_interval_seconds) },
    { label: t("params.surv.houseShare"), value: String(row.house_share_bps) },
    { label: t("params.surv.houseWindow"), value: String(row.house_window_seconds) },
    { label: t("params.effective"), value: when(row.effective_at) },
  ];
}
