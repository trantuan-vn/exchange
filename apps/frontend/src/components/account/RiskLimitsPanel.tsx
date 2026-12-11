"use client";

import { useCallback, useEffect, useState } from "react";
import { getApiUrl } from "@/lib/api";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { translate, useT } from "@/lib/i18n";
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

async function apiJson<T>(path: string, token: string | null, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body) headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const response = await fetch(`${getApiUrl()}${path}`, { ...init, headers });
  const payload = (await response.json().catch(() => null)) as { error?: string } | T | null;
  if (!response.ok) {
    const message = payload && typeof payload === "object" && "error" in payload ? payload.error : undefined;
    throw new Error(message || "Request failed");
  }
  return payload as T;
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
  const [account, setAccount] = useState<RiskLimitValues | null>(null);
  const [orderQuote, setOrderQuote] = useState("");
  const [openOrders, setOpenOrders] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const token = client.rest.getSessionToken();
    const next = await apiJson<RiskLimitsResponse>("/api/risk-limits", token);
    setVenue(next.venue);
    setAccount(next.account);
    setOrderQuote(next.account.max_order_quote ?? "");
    setOpenOrders(next.account.max_open_orders == null ? "" : String(next.account.max_open_orders));
  }, [client]);

  useEffect(() => {
    if (!isAuthenticated) return;
    let cancelled = false;
    void load().catch(() => {
      if (!cancelled) setError(translate(useUiStore.getState().locale, "account.limits.failed"));
    });
    return () => {
      cancelled = true;
    };
  }, [isAuthenticated, load]);

  if (!isAuthenticated) {
    return <p className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">{t("account.limits.login")}</p>;
  }

  const save = async () => {
    const quote = orderQuote.trim();
    const opens = openOrders.trim();
    if ((quote && !/^\d+$/.test(quote)) || (opens && !/^\d+$/.test(opens))) {
      setSaved(false);
      setError(t("account.limits.failed"));
      return;
    }
    const body: RiskLimitValues = {
      max_orders_per_minute: account?.max_orders_per_minute ?? null,
      max_daily_loss_quote: account?.max_daily_loss_quote ?? null,
      price_band_bps: account?.price_band_bps ?? null,
      api_read_per_10s: account?.api_read_per_10s ?? null,
      api_trade_per_10s: account?.api_trade_per_10s ?? null,
      max_order_quote: quote || null,
      max_open_orders: opens ? Number(opens) : null,
    };
    setBusy(true);
    setError(null);
    setSaved(false);
    try {
      const token = client.rest.getSessionToken();
      const next = await apiJson<RiskLimitsResponse>("/api/risk-limits", token, {
        method: "PUT",
        body: JSON.stringify(body),
      });
      setVenue(next.venue);
      setAccount(next.account);
      setOrderQuote(next.account.max_order_quote ?? "");
      setOpenOrders(next.account.max_open_orders == null ? "" : String(next.account.max_open_orders));
      setSaved(true);
    } catch (err) {
      setError(err instanceof Error && err.message ? err.message : t("account.limits.failed"));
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
        <label className="block text-xs text-text-dim">
          {t("account.limits.order")}
          <input
            inputMode="numeric"
            className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 font-mono text-sm text-text"
            value={orderQuote}
            placeholder={venue?.max_order_quote ?? ""}
            onChange={(event) => {
              setSaved(false);
              setOrderQuote(event.target.value);
            }}
          />
          <span className="mt-1 block">
            {t("account.limits.venue")}: {formatAmount(venue?.max_order_quote, locale)}
          </span>
        </label>
        <label className="block text-xs text-text-dim">
          {t("account.limits.open")}
          <input
            inputMode="numeric"
            className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 font-mono text-sm text-text"
            value={openOrders}
            placeholder={venue?.max_open_orders == null ? "" : String(venue.max_open_orders)}
            onChange={(event) => {
              setSaved(false);
              setOpenOrders(event.target.value);
            }}
          />
          <span className="mt-1 block">
            {t("account.limits.venue")}: {formatAmount(venue?.max_open_orders, locale)}
          </span>
        </label>
        </div>
        <p className="text-xs text-text-dim">{t("account.limits.blank")}</p>
        {error && <p className="text-sm text-down">{error}</p>}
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
