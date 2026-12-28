"use client";

import { useCallback, useEffect, useState } from "react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { SessionApiError, sessionJson } from "@/lib/bots";
import { translate, useT, type I18nKey } from "@/lib/i18n";
import { useUiStore } from "@/lib/ui-store";

type RiskLimitValues = {
  max_order_quote?: string | null;
  max_open_orders?: number | null;
  max_orders_per_minute?: number | null;
  max_daily_loss_quote?: string | null;
  price_band_bps?: number | null;
  api_read_per_10s?: number | null;
  api_trade_per_10s?: number | null;
};

type RiskLimitsResponse = {
  venue: RiskLimitValues;
  account: RiskLimitValues;
  effective: RiskLimitValues;
};

type Field = keyof RiskLimitValues;

/** Quote amounts travel as integer strings; the rest are integers. */
const FIELDS: { key: Field; label: I18nKey; quote: boolean }[] = [
  { key: "max_order_quote", label: "account.limits.order", quote: true },
  { key: "max_open_orders", label: "account.limits.open", quote: false },
  { key: "max_orders_per_minute", label: "account.limits.perMinute", quote: false },
  { key: "max_daily_loss_quote", label: "account.limits.dailyLoss", quote: true },
  { key: "price_band_bps", label: "account.limits.band", quote: false },
  { key: "api_read_per_10s", label: "account.limits.apiRead", quote: false },
  { key: "api_trade_per_10s", label: "account.limits.apiTrade", quote: false },
];

type Draft = Record<Field, string>;

function toDraft(values: RiskLimitValues): Draft {
  return Object.fromEntries(FIELDS.map(({ key }) => [key, values[key] == null ? "" : String(values[key])])) as Draft;
}

function formatAmount(value: string | number | null | undefined, locale: string): string {
  if (value == null || value === "") return "—";
  try {
    return new Intl.NumberFormat(locale === "vi" ? "vi-VN" : "en-US").format(BigInt(value));
  } catch {
    return String(value);
  }
}

export function RiskLimitsPanel() {
  const t = useT();
  const client = useExchangeClient();
  const locale = useUiStore((state) => state.locale);
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const [venue, setVenue] = useState<RiskLimitValues | null>(null);
  const [effective, setEffective] = useState<RiskLimitValues | null>(null);
  const [draft, setDraft] = useState<Draft>(() => toDraft({}));
  const [error, setError] = useState<{ sentence: string; code?: string } | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);

  const apply = (next: RiskLimitsResponse) => {
    setVenue(next.venue);
    setEffective(next.effective);
    setDraft(toDraft(next.account));
  };

  const load = useCallback(async () => {
    const next = await sessionJson<RiskLimitsResponse>("/api/risk-limits", client.rest.getSessionToken());
    apply(next.body);
  }, [client]);

  useEffect(() => {
    if (!isAuthenticated) return;
    let cancelled = false;
    void load().catch(() => {
      if (!cancelled) setError({ sentence: translate(useUiStore.getState().locale, "account.limits.failed") });
    });
    return () => {
      cancelled = true;
    };
  }, [isAuthenticated, load]);

  if (!isAuthenticated) {
    return (
      <p className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">
        {t("account.limits.login")}
      </p>
    );
  }

  const save = async () => {
    const body: RiskLimitValues = {};
    for (const { key, quote } of FIELDS) {
      const value = draft[key].trim();
      if (value && !/^\d+$/.test(value)) {
        setSaved(false);
        setError({ sentence: t("account.limits.integer") });
        return;
      }
      (body as Record<Field, string | number | null>)[key] = value ? (quote ? value : Number(value)) : null;
    }
    setBusy(true);
    setError(null);
    setSaved(false);
    try {
      const next = await sessionJson<RiskLimitsResponse>("/api/risk-limits", client.rest.getSessionToken(), {
        method: "PUT",
        body: JSON.stringify(body),
      });
      apply(next.body);
      setSaved(true);
    } catch (err) {
      const code = err instanceof SessionApiError ? err.code : undefined;
      setError({
        sentence: code === "RISK_LIMIT" ? t("account.limits.overVenue") : t("account.limits.failed"),
        code,
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      <p className="text-sm text-text-dim">{t("account.limits.lead")}</p>
      <form
        className="space-y-4 rounded-lg border border-line bg-surface p-4"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <div className="grid gap-4 sm:grid-cols-2">
          {FIELDS.map(({ key, label }) => (
            <label key={key} className="block text-xs text-text-dim">
              {t(label)}
              <input
                inputMode="numeric"
                className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 font-mono text-sm text-text"
                value={draft[key]}
                placeholder={venue?.[key] == null ? "" : String(venue[key])}
                onChange={(event) => {
                  setSaved(false);
                  setDraft((current) => ({ ...current, [key]: event.target.value }));
                }}
              />
              <span className="mt-1 block tabular-nums">
                {t("account.limits.venue")}: {formatAmount(venue?.[key], locale)}
              </span>
              <span className="mt-0.5 block tabular-nums">
                {t("account.limits.effective")}: {formatAmount(effective?.[key], locale)}
              </span>
            </label>
          ))}
        </div>
        <p className="text-xs text-text-dim">{t("account.limits.blank")}</p>
        {error && (
          <p className="text-sm text-down">
            {error.sentence} {error.code && <span className="text-text-dim">{error.code}</span>}
          </p>
        )}
        {saved && !error && <p className="text-sm text-text">{t("account.limits.saved")}</p>}
        <button
          type="submit"
          disabled={busy || venue === null}
          className="inline-flex h-9 items-center rounded-md bg-brand px-3 text-sm font-medium text-primary-foreground disabled:opacity-60"
        >
          {busy ? t("account.limits.saving") : t("account.limits.save")}
        </button>
      </form>
    </div>
  );
}
