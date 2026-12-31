"use client";

import Link from "next/link";
import { useParams } from "next/navigation";
import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DossierViewer, type DossierView } from "@/components/DossierViewer";
import { ScreeningForm } from "@/components/ScreeningForm";
import { DualBlock, Toast } from "@/components/desk";
import { Badge, Button, PageHeader, Panel, StatusBadge, fieldClass } from "@/components/ui";
import {
  confirmingSeat,
  dualBody,
  dualWaiting,
  hasRole,
  loadStaff,
  opsJson,
  reasonError,
  type DualPending,
} from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Limits = {
  max_order_quote: string | null;
  max_open_orders: number | null;
  max_orders_per_minute: number | null;
  max_daily_loss_quote: string | null;
  price_band_bps: number | null;
  api_read_per_10s: number | null;
  api_trade_per_10s: number | null;
};

type Account = {
  account_id: string;
  status: string;
  party_kind?: string | null;
  screening?: string | null;
  status_history?: Array<{ status: string; at: string }>;
  close_only?: boolean;
  alerts?: Array<{ id: string; rule: string; created_at: string }>;
  risk_limits?: Limits | null;
  pattern_flagged?: boolean;
  withdrawals?: Array<{ id: string; token: string; amount: string; status: string; created_at: string }>;
  daily_remaining?: Array<{ token: string; remaining: string; account_daily: string; used: string }>;
};

type Dossier = DossierView & {
  screening?: Array<{ outcome: string }>;
};

function looser(next: string, current: string | number | null | undefined): boolean {
  if (current === null || current === undefined || current === "") return false;
  if (!next.trim()) return true;
  return Number(next) > Number(current);
}

export default function AccountPage() {
  const { t, locale } = useI18n();
  const params = useParams<{ id: string }>();
  const [staffReady, setStaffReady] = useState(false);
  const [allowed, setAllowed] = useState(false);
  const [body, setBody] = useState<Account | null>(null);
  const [denied, setDenied] = useState(false);
  const [dossier, setDossier] = useState<Dossier | null>(null);
  const [viewing, setViewing] = useState(false);
  const [viewError, setViewError] = useState<string | null>(null);
  const [reason, setReason] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [maxOrder, setMaxOrder] = useState("");
  const [maxOpen, setMaxOpen] = useState("");
  const [perMin, setPerMin] = useState("");
  const [dailyLoss, setDailyLoss] = useState("");
  const [band, setBand] = useState("");
  const [apiRead, setApiRead] = useState("");
  const [apiTrade, setApiTrade] = useState("");
  const staff = typeof window === "undefined" ? null : loadStaff();
  const from = typeof window === "undefined" ? "/" : new URLSearchParams(window.location.search).get("from") || "/";
  const back = from.startsWith("/") ? from : "/";

  const load = useCallback(async () => {
    const current = loadStaff();
    const can =
      hasRole(current, "kyc") ||
      hasRole(current, "compliance") ||
      hasRole(current, "withdrawals") ||
      hasRole(current, "market");
    setAllowed(can);
    setStaffReady(true);
    if (!can) {
      setDenied(true);
      setBody(null);
      return;
    }
    const { ok, body: next } = await opsJson<Account>(`/ops/accounts/${params.id}`);
    if (!ok) {
      setDenied(true);
      setBody(null);
      return;
    }
    setDenied(false);
    setBody(next);
    const limits = next.risk_limits;
    setMaxOrder(limits?.max_order_quote ?? "");
    setMaxOpen(limits?.max_open_orders != null ? String(limits.max_open_orders) : "");
    setPerMin(limits?.max_orders_per_minute != null ? String(limits.max_orders_per_minute) : "");
    setDailyLoss(limits?.max_daily_loss_quote ?? "");
    setBand(limits?.price_band_bps != null ? String(limits.price_band_bps) : "");
    setApiRead(limits?.api_read_per_10s != null ? String(limits.api_read_per_10s) : "");
    setApiTrade(limits?.api_trade_per_10s != null ? String(limits.api_trade_per_10s) : "");
  }, [params.id]);

  useEffect(() => {
    void load();
    return () => {
      setDossier(null);
      setBody(null);
    };
  }, [load]);

  useEffect(() => {
    if (!allowed || !hasRole(loadStaff(), "kyc") || from !== "/kyc") return;
    void viewDocs();
    // Open the dossier when the reviewer arrives from the KYC queue.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [allowed, from, params.id]);

  async function viewDocs() {
    setViewing(true);
    setViewError(null);
    const { ok, body: next } = await opsJson<Dossier>("/ops/kyc/view", {
      method: "POST",
      body: JSON.stringify({ account_id: params.id }),
    });
    setViewing(false);
    if (ok) setDossier(next);
    else setViewError(t("account.viewFailed"));
  }

  async function decide(status: string, pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setMessage(t(problem));
    }
    const {
      ok,
      status: http,
      body: next,
    } = await opsJson<{ code?: string }>("/ops/kyc/decide", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { account_id: params.id, status, reason })),
    });
    setMessage(
      ok
        ? t("action.recorded")
        : dualWaiting(http, next.code)
          ? t("dual.wait")
          : next.code === "SELF_APPROVAL"
            ? t("kyc.self")
            : next.code === "SCREENING_REQUIRED"
              ? t("kyc.needScreen")
              : next.code === "SCREENING_BLOCKED"
                ? t("kyc.blocked")
                : next.code || t("kyc.forbidden")
    );
    if (ok) {
      setReason("");
      await load();
    }
  }

  async function closeOnly(enabled: boolean) {
    const { ok } = await opsJson("/ops/accounts/close-only", {
      method: "POST",
      body: JSON.stringify({ account_id: params.id, enabled }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
    if (ok) await load();
  }

  async function writeLimits(pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setMessage(t(problem));
    }
    const {
      ok,
      status,
      body: next,
    } = await opsJson<{ code?: string }>("/ops/accounts/risk-limits", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          account_id: params.id,
          max_order_quote: maxOrder || null,
          max_open_orders: maxOpen ? Number(maxOpen) : null,
          max_orders_per_minute: perMin ? Number(perMin) : null,
          max_daily_loss_quote: dailyLoss || null,
          price_band_bps: band ? Number(band) : null,
          api_read_per_10s: apiRead ? Number(apiRead) : null,
          api_trade_per_10s: apiTrade ? Number(apiTrade) : null,
          reason,
        })
      ),
    });
    setMessage(
      ok
        ? t("action.recorded")
        : dualWaiting(status, next.code)
          ? t("dual.wait")
          : next.code === "SELF_APPROVAL"
            ? t("kyc.self")
            : next.code || t("kyc.forbidden")
    );
    if (ok) {
      setReason("");
      await load();
    }
  }

  const limits = body?.risk_limits;
  const loosen =
    looser(maxOrder, limits?.max_order_quote) ||
    looser(maxOpen, limits?.max_open_orders) ||
    looser(perMin, limits?.max_orders_per_minute) ||
    looser(dailyLoss, limits?.max_daily_loss_quote) ||
    looser(band, limits?.price_band_bps) ||
    looser(apiRead, limits?.api_read_per_10s) ||
    looser(apiTrade, limits?.api_trade_per_10s);
  if (!staffReady) {
    return (
      <Shell roles={["kyc", "compliance", "withdrawals", "market"]}>
        <PageHeader title={shortId(params.id)} />
      </Shell>
    );
  }

  return (
    <Shell roles={["kyc", "compliance", "withdrawals", "market"]}>
      <PageHeader title={shortId(params.id)} />
      <p className="mb-3 text-sm">
        <Link href={back} className="text-brand">
          {t("account.back")}
        </Link>
      </p>
      {denied || !allowed ? (
        <p>{t("account.denied")}</p>
      ) : (
        <div className="space-y-4">
          <Panel className="space-y-4 p-4 text-sm">
            <p className="text-xs uppercase tracking-wide text-text-dim">{t("account.summary")}</p>
            <div className="grid gap-3 sm:grid-cols-3">
              <div className="rounded-lg border border-line bg-canvas px-3 py-3">
                <p className="text-xs text-text-dim">{t("kyc.status")}</p>
                <div className="mt-2">
                  <StatusBadge code={body?.status} empty="kyc.party.unknown" hideCode />
                </div>
              </div>
              {hasRole(staff, "kyc") && (
                <div className="rounded-lg border border-line bg-canvas px-3 py-3">
                  <p className="text-xs text-text-dim">{t("kyc.party")}</p>
                  <div className="mt-2">
                    <StatusBadge code={body?.party_kind} empty="kyc.party.unknown" hideCode />
                  </div>
                </div>
              )}
              {hasRole(staff, "kyc") && (
                <div className="rounded-lg border border-line bg-canvas px-3 py-3">
                  <p className="text-xs text-text-dim">{t("kyc.col.screen")}</p>
                  <div className="mt-2">
                    <StatusBadge code={body?.screening} empty="kyc.screen.none" hideCode />
                  </div>
                </div>
              )}
            </div>
            {hasRole(staff, "kyc") && (
              <>
                <div className="flex flex-wrap items-center gap-2">
                  <Button type="button" variant="brand" disabled={viewing} onClick={() => void viewDocs()}>
                    {viewing ? t("account.viewing") : t("account.view")}
                  </Button>
                  {viewError ? <p className="text-sm text-danger">{viewError}</p> : null}
                </div>
                {body?.status === "in_review" && (
                  <div className="space-y-2">
                    <ScreeningForm
                      accountId={params.id}
                      onRecorded={async () => {
                        setMessage(t("action.recorded"));
                        await load();
                      }}
                    />
                    {!body.screening && <p className="text-sm text-warn">{t("kyc.needScreen")}</p>}
                    <ReasonBox value={reason} onChange={setReason} />
                    <div className="flex flex-wrap gap-2">
                      {body.screening === "clear" && (
                        <Button type="button" disabled={!staff?.may_approve} onClick={() => void decide("approved")}>
                          {t("kyc.approve")}
                        </Button>
                      )}
                      <Button
                        type="button"
                        variant="danger"
                        disabled={!staff?.may_approve}
                        onClick={() => void decide("draft")}
                      >
                        {t("kyc.reject")}
                      </Button>
                    </div>
                    {(body.screening === "hit_pep" || body.screening === "inconclusive") && (
                      <DualBlock
                        role="kyc"
                        kind="kyc_decide"
                        target={`${params.id}:approved`}
                        reason={reason}
                        onReason={setReason}
                        needReason
                        onConfirm={(pending) => void decide("approved", pending)}
                      />
                    )}
                    {body.screening === "hit_sanctions" && <p className="text-danger">{t("kyc.blocked")}</p>}
                  </div>
                )}
                {Array.isArray(body?.status_history) && body.status_history.length > 0 && (
                  <div>
                    <p className="mb-2 text-xs text-text-dim">{t("account.history")}</p>
                    <ol className="divide-y divide-line overflow-hidden rounded-lg border border-line">
                      {body.status_history.map((row) => (
                        <li
                          key={`${row.status}-${row.at}`}
                          className="flex items-center justify-between gap-3 bg-canvas px-3 py-2"
                        >
                          <StatusBadge code={row.status} empty="kyc.party.unknown" hideCode />
                          <span className="num text-xs text-text-dim">{formatWhen(row.at, locale)}</span>
                        </li>
                      ))}
                    </ol>
                  </div>
                )}
              </>
            )}
          </Panel>
          {dossier ? (
            <Panel className="p-4">
              <DossierViewer view={dossier} />
            </Panel>
          ) : null}
          {hasRole(staff, "compliance") && (
            <Panel className="space-y-3 p-4 text-sm">
              {typeof body?.close_only === "boolean" && (
                <div className="flex items-center justify-between gap-3">
                  <p className="text-text-dim">{t("alerts.closeOnly")}</p>
                  <Badge tone={body.close_only ? "warn" : "neutral"}>
                    {body.close_only ? t("params.on") : t("params.off")}
                  </Badge>
                </div>
              )}
              {body?.status === "restricted" && (
                <div className="space-y-2">
                  <p className="text-text-dim">{t("alerts.closeOnlyHint")}</p>
                  <Button type="button" variant="danger" onClick={() => void closeOnly(!body.close_only)}>
                    {t("alerts.closeOnly")}
                  </Button>
                </div>
              )}
              {body?.status === "approved" && body.pattern_flagged && (
                <div className="space-y-2">
                  <ReasonBox value={reason} onChange={setReason} />
                  <Button type="button" variant="danger" onClick={() => void decide("restricted")}>
                    {t("account.restrict")}
                  </Button>
                </div>
              )}
              {Array.isArray(body?.alerts) && (
                <div>
                  <p className="mb-2 text-xs text-text-dim">{t("account.alerts")}</p>
                  {body.alerts.length === 0 ? (
                    <p className="text-text-dim">{t("account.noAlerts")}</p>
                  ) : (
                    <ul className="divide-y divide-line overflow-hidden rounded-lg border border-line">
                      {body.alerts.map((row) => (
                        <li key={row.id} className="flex items-center justify-between gap-3 bg-canvas px-3 py-2">
                          <span>{row.rule}</span>
                          <span className="num text-xs text-text-dim">{formatWhen(row.created_at, locale)}</span>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              )}
            </Panel>
          )}
          {hasRole(staff, "withdrawals") &&
            (Array.isArray(body?.daily_remaining) || (body?.withdrawals?.length ?? 0) > 0) && (
              <Panel className="space-y-3 p-4 text-sm">
                {Array.isArray(body?.daily_remaining) && (
                  <div>
                    <p className="mb-2 text-xs text-text-dim">{t("account.daily")}</p>
                    {body.daily_remaining.length === 0 ? (
                      <p className="text-text-dim">{t("account.noDaily")}</p>
                    ) : (
                      <ul className="divide-y divide-line overflow-hidden rounded-lg border border-line">
                        {body.daily_remaining.map((row) => (
                          <li
                            key={row.token}
                            className="num flex items-center justify-between gap-3 bg-canvas px-3 py-2"
                          >
                            <span>{row.token}</span>
                            <span>
                              {row.remaining} / {row.account_daily}
                            </span>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                )}
                {Array.isArray(body?.withdrawals) && body.withdrawals.length > 0 && (
                  <ul className="divide-y divide-line overflow-hidden rounded-lg border border-line">
                    {body.withdrawals.map((row) => (
                      <li key={row.id} className="flex items-center justify-between gap-3 bg-canvas px-3 py-2">
                        <span>
                          {shortId(row.id)} {row.token} {row.amount}
                        </span>
                        <StatusBadge code={row.status} empty="kyc.party.unknown" hideCode />
                      </li>
                    ))}
                  </ul>
                )}
              </Panel>
            )}
          {(hasRole(staff, "compliance") || hasRole(staff, "market")) && (
            <Panel className="space-y-3 p-4">
              <h2 className="text-sm">{t("account.limits")}</h2>
              <div className="grid gap-2 sm:grid-cols-2">
                <label className="text-xs text-text-dim">
                  {t("account.maxOrder")} · {t("risk.current")} {limits?.max_order_quote ?? "—"}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={maxOrder}
                    onChange={(event) => setMaxOrder(event.target.value)}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.maxOpen")} · {t("risk.current")} {limits?.max_open_orders ?? "—"}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={maxOpen}
                    onChange={(event) => setMaxOpen(event.target.value)}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.perMin")} · {t("risk.current")} {limits?.max_orders_per_minute ?? "—"}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={perMin}
                    onChange={(event) => setPerMin(event.target.value)}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.dailyLoss")} · {t("risk.current")} {limits?.max_daily_loss_quote ?? "—"}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={dailyLoss}
                    onChange={(event) => setDailyLoss(event.target.value)}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.band")} · {t("risk.current")} {limits?.price_band_bps ?? "—"}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={band}
                    onChange={(event) => setBand(event.target.value)}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.apiRead")} · {t("risk.current")} {limits?.api_read_per_10s ?? "—"}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={apiRead}
                    onChange={(event) => setApiRead(event.target.value)}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.apiTrade")} · {t("risk.current")} {limits?.api_trade_per_10s ?? "—"}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={apiTrade}
                    onChange={(event) => setApiTrade(event.target.value)}
                  />
                </label>
              </div>
              <ReasonBox value={reason} onChange={setReason} />
              {loosen ? (
                <DualBlock
                  role={hasRole(staff, "compliance") ? "compliance" : "market"}
                  kind="account_risk"
                  target={params.id}
                  disabled={!staff?.may_approve}
                  confirmLabel={t("account.loosen")}
                  onConfirm={(pending) => void writeLimits(pending)}
                />
              ) : (
                <Button type="button" disabled={!staff?.may_approve} onClick={() => void writeLimits()}>
                  {t("account.tighten")}
                </Button>
              )}
            </Panel>
          )}
          <Toast text={message} />
        </div>
      )}
    </Shell>
  );
}
