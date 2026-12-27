"use client";

import Link from "next/link";
import { useParams } from "next/navigation";
import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DualBlock, Toast } from "@/components/desk";
import { Button, PageHeader, Panel, StatusBadge, fieldClass } from "@/components/ui";
import { hasRole, loadStaff, opsJson, reasonError } from "@/lib/ops";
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

type Dossier = {
  documents: Array<{ id?: string; content_type?: string; bytes_base64?: string }>;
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
  const [reason, setReason] = useState("");
  const [actorB, setActorB] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [maxOrder, setMaxOrder] = useState("");
  const [maxOpen, setMaxOpen] = useState("");
  const [perMin, setPerMin] = useState("");
  const [dailyLoss, setDailyLoss] = useState("");
  const [band, setBand] = useState("");
  const [apiRead, setApiRead] = useState("");
  const [apiTrade, setApiTrade] = useState("");
  const staff = typeof window === "undefined" ? null : loadStaff();
  const from =
    typeof window === "undefined" ? "/" : new URLSearchParams(window.location.search).get("from") || "/";
  const back = from.startsWith("/") ? from : "/";

  const load = useCallback(async () => {
    const current = loadStaff();
    const can = hasRole(current, "kyc") || hasRole(current, "compliance") || hasRole(current, "withdrawals");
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

  async function viewDocs() {
    const { ok, body: next } = await opsJson<Dossier>("/ops/kyc/view", {
      method: "POST",
      body: JSON.stringify({ account_id: params.id }),
    });
    if (ok) setDossier(next);
  }

  async function decide(status: string, second?: string) {
    const problem = reasonError(reason);
    if (problem) return setMessage(t(problem));
    const { ok, body: next } = await opsJson<{ code?: string }>("/ops/kyc/decide", {
      method: "POST",
      body: JSON.stringify({
        account_id: params.id,
        status,
        reason,
        actor_b: second || null,
      }),
    });
    setMessage(ok ? t("action.recorded") : next.code || t("kyc.forbidden"));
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

  async function writeLimits(second?: string) {
    const problem = reasonError(reason);
    if (problem) return setMessage(t(problem));
    const { ok, body: next } = await opsJson<{ code?: string }>("/ops/accounts/risk-limits", {
      method: "POST",
      body: JSON.stringify({
        account_id: params.id,
        max_order_quote: maxOrder || null,
        max_open_orders: maxOpen ? Number(maxOpen) : null,
        max_orders_per_minute: perMin ? Number(perMin) : null,
        max_daily_loss_quote: dailyLoss || null,
        price_band_bps: band ? Number(band) : null,
        api_read_per_10s: apiRead ? Number(apiRead) : null,
        api_trade_per_10s: apiTrade ? Number(apiTrade) : null,
        actor_b: second || null,
        reason,
      }),
    });
    setMessage(ok ? t("action.recorded") : next.code || t("kyc.forbidden"));
    if (ok) {
      setReason("");
      setActorB("");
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
  const when = new Date().toLocaleString(locale === "en" ? "en-GB" : "vi-VN");

  if (!staffReady) {
    return (
      <Shell roles={["kyc", "compliance", "withdrawals"]}>
        <PageHeader title={shortId(params.id)} />
      </Shell>
    );
  }

  return (
    <Shell roles={["kyc", "compliance", "withdrawals"]}>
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
          <Panel className="space-y-2 p-4 text-sm">
            <p>
              {t("kyc.status")} <StatusBadge code={body?.status} empty="kyc.party.unknown" />
            </p>
            {hasRole(staff, "kyc") && (
              <>
                {typeof body?.party_kind === "string" && (
                  <p>
                    {t("kyc.party")} <StatusBadge code={body.party_kind} empty="kyc.party.unknown" />
                  </p>
                )}
                {typeof body?.screening === "string" && (
                  <p>
                    {t("kyc.col.screen")} <StatusBadge code={body.screening} empty="kyc.screen.none" />
                  </p>
                )}
                {Array.isArray(body?.status_history) && (
                  <div>
                    <p className="text-text-dim">{t("account.history")}</p>
                    <ul>
                      {body.status_history.map((row) => (
                        <li key={`${row.status}-${row.at}`}>
                          <StatusBadge code={row.status} empty="kyc.party.unknown" /> {formatWhen(row.at, locale)}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
                <Button type="button" onClick={() => void viewDocs()}>
                  {t("account.view")}
                </Button>
                {dossier && (
                  <div className="mt-3 grid gap-3 sm:grid-cols-2">
                    {dossier.documents.map((document) => {
                      if (!document.bytes_base64) return null;
                      return (
                        <div
                          key={document.id}
                          className="relative inline-block overflow-hidden rounded-md border border-line bg-canvas"
                        >
                          <img
                            alt=""
                            src={`data:${document.content_type};base64,${document.bytes_base64}`}
                            className="max-h-64 w-full object-contain"
                          />
                          <span className="pointer-events-none absolute inset-0 flex items-center justify-center">
                            <span className="-rotate-12 text-center text-sm font-medium text-warn">
                              {staff?.display_name}
                              <br />
                              {when}
                            </span>
                          </span>
                        </div>
                      );
                    })}
                  </div>
                )}
                {body?.status === "in_review" && (
                  <div className="space-y-2 pt-2">
                    <ReasonBox value={reason} onChange={setReason} />
                    <div className="flex flex-wrap gap-2">
                      {body.screening !== "hit_sanctions" && (
                        <Button type="button" disabled={!staff?.may_approve} onClick={() => void decide("approved")}>
                          {t("kyc.approve")}
                        </Button>
                      )}
                      <Button
                        type="button"
                        variant="danger"
                        disabled={!staff?.may_approve}
                        onClick={() => void decide("rejected")}
                      >
                        {t("kyc.reject")}
                      </Button>
                    </div>
                    {(body.screening === "hit_pep" || body.screening === "inconclusive") && (
                      <DualBlock
                        role="kyc"
                        actorB={actorB}
                        onActorB={setActorB}
                        reason={reason}
                        onReason={setReason}
                        needReason
                        onConfirm={() => void decide("approved", actorB)}
                      />
                    )}
                    {body.screening === "hit_sanctions" && <p className="text-danger">{t("kyc.blocked")}</p>}
                  </div>
                )}
              </>
            )}
            {hasRole(staff, "compliance") && (
              <>
                {typeof body?.close_only === "boolean" && (
                  <p>
                    {t("alerts.closeOnly")} {body.close_only ? t("params.on") : t("params.off")}
                  </p>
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
                    <p className="text-text-dim">{t("account.alerts")}</p>
                    <ul>
                      {body.alerts.map((row) => (
                        <li key={row.id}>
                          {row.rule} {formatWhen(row.created_at, locale)}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
              </>
            )}
            {hasRole(staff, "withdrawals") && (
              <>
                {Array.isArray(body?.daily_remaining) && (
                  <div>
                    <p className="text-text-dim">{t("account.daily")}</p>
                    <ul>
                      {body.daily_remaining.map((row) => (
                        <li key={row.token} className="num">
                          {row.token} {row.remaining} / {row.account_daily}
                        </li>
                      ))}
                    </ul>
                  </div>
                )}
                {Array.isArray(body?.withdrawals) && (
                  <ul>
                    {body.withdrawals.map((row) => (
                      <li key={row.id}>
                        {shortId(row.id)} {row.token} {row.amount}{" "}
                        <StatusBadge code={row.status} empty="kyc.party.unknown" />
                      </li>
                    ))}
                  </ul>
                )}
              </>
            )}
          </Panel>
          {(hasRole(staff, "compliance") || hasRole(staff, "market")) && (
            <Panel className="space-y-3 p-4">
              <h2 className="text-sm">{t("account.limits")}</h2>
              <div className="grid gap-2 sm:grid-cols-2">
                <label className="text-xs text-text-dim">
                  {t("account.maxOrder")} · {t("risk.current")} {limits?.max_order_quote ?? "—"}
                  <input className={`${fieldClass} mt-1`} value={maxOrder} onChange={(event) => setMaxOrder(event.target.value)} />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.maxOpen")} · {t("risk.current")} {limits?.max_open_orders ?? "—"}
                  <input className={`${fieldClass} mt-1`} value={maxOpen} onChange={(event) => setMaxOpen(event.target.value)} />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.perMin")} · {t("risk.current")} {limits?.max_orders_per_minute ?? "—"}
                  <input className={`${fieldClass} mt-1`} value={perMin} onChange={(event) => setPerMin(event.target.value)} />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.dailyLoss")} · {t("risk.current")} {limits?.max_daily_loss_quote ?? "—"}
                  <input className={`${fieldClass} mt-1`} value={dailyLoss} onChange={(event) => setDailyLoss(event.target.value)} />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.band")} · {t("risk.current")} {limits?.price_band_bps ?? "—"}
                  <input className={`${fieldClass} mt-1`} value={band} onChange={(event) => setBand(event.target.value)} />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.apiRead")} · {t("risk.current")} {limits?.api_read_per_10s ?? "—"}
                  <input className={`${fieldClass} mt-1`} value={apiRead} onChange={(event) => setApiRead(event.target.value)} />
                </label>
                <label className="text-xs text-text-dim">
                  {t("account.apiTrade")} · {t("risk.current")} {limits?.api_trade_per_10s ?? "—"}
                  <input className={`${fieldClass} mt-1`} value={apiTrade} onChange={(event) => setApiTrade(event.target.value)} />
                </label>
              </div>
              <ReasonBox value={reason} onChange={setReason} />
              {loosen ? (
                <DualBlock
                  role={hasRole(staff, "compliance") ? "compliance" : "market"}
                  actorB={actorB}
                  onActorB={setActorB}
                  disabled={!staff?.may_approve}
                  confirmLabel={t("account.loosen")}
                  onConfirm={() => void writeLimits(actorB)}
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
