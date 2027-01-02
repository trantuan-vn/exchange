"use client";

import Link from "next/link";
import { useParams, useRouter } from "next/navigation";
import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { ConfirmDestroy, DualBlock, TabBar, Toast } from "@/components/desk";
import { MarketDraftPanel } from "@/components/draft";
import { Button, EmptyRow, Note, PageHeader, Panel, StatusBadge, fieldClass, td, th } from "@/components/ui";
import {
  confirmingSeat,
  dualBody,
  dualMessage,
  hasRole,
  loadStaff,
  localInputValue,
  marketApiPath,
  marketHref,
  opsJson,
  reasonError,
  toRfc3339,
  type DualPending,
} from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Detail = {
  id: string;
  base?: string;
  quote?: string;
  draft_blocker?: string | null;
  status: string;
  investor_scope: string;
  tick_size: string;
  lot_size: string;
  min_size: string;
  max_slippage_bps: number;
  open_orders: number;
  halted_by: string | null;
  circuit: { band_bps: number; window_seconds: number; effective_at: string } | null;
  fee: { maker_fee_bps: number; taker_fee_bps: number; vat_bps: number; effective_at: string } | null;
  listing_missing: string[];
  param_history?: Array<{
    tick_size: string;
    lot_size: string;
    min_size: string;
    effective_at: string;
    actor_a?: string | null;
    reason?: string | null;
  }>;
  circuit_history?: Array<{
    band_bps: number;
    window_seconds: number;
    effective_at: string;
    created_by?: string;
  }>;
  risk_history?: Array<{
    max_slippage_bps: number;
    effective_at: string;
    created_by?: string;
  }>;
};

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

export default function MarketDetailPage() {
  const { t, locale } = useI18n();
  const params = useParams<{ id: string | string[] }>();
  const id = Array.isArray(params.id) ? params.id.join("/") : params.id;
  const staff = typeof window === "undefined" ? null : loadStaff();
  const canMarket = hasRole(staff, "market");
  const canLegal = hasRole(staff, "legal");
  const router = useRouter();
  const [detail, setDetail] = useState<Detail | null>(null);
  const [pilotOpen, setPilotOpen] = useState(false);
  const [bookHalted, setBookHalted] = useState(false);
  const [reason, setReason] = useState("");
  const [confirm, setConfirm] = useState("");
  const [tick, setTick] = useState("");
  const [lot, setLot] = useState("");
  const [min, setMin] = useState("");
  const [effective, setEffective] = useState(localInputValue());
  const [band, setBand] = useState("500");
  const [windowSec, setWindowSec] = useState("60");
  const [slip, setSlip] = useState("500");
  const [note, setNote] = useState<string | null>(null);
  const [statusPending, setStatusPending] = useState<DualPending | null>(null);
  const [tab, setTab] = useState("overview");

  const load = useCallback(async () => {
    const { ok, body } = await opsJson<Detail>(marketApiPath(id));
    if (ok) {
      setDetail(body);
      setTick(body.tick_size);
      setLot(body.lot_size);
      setMin(body.min_size);
      setSlip(String(body.max_slippage_bps));
    }
    const markets = await opsJson<{ trading_halted?: boolean }>("/ops/markets");
    setBookHalted(Boolean(markets.body.trading_halted));
    const pilot = await opsJson<{ pilot_open?: boolean }>("/ops/pilot");
    setPilotOpen(Boolean(pilot.body.pilot_open));
  }, [id]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const next = new URLSearchParams(window.location.search).get("tab");
    if (next) setTab(next);
    if (next) return;
    void opsJson<{ open?: DualPending[] }>("/ops/dual").then((body) => {
      const waiting = body.ok ? (body.body.open ?? []) : [];
      const mine = waiting.find((row) => (row.target ?? "").split(":")[0] === id);
      if (!mine?.kind) return;
      if (mine.kind === "market_params") setTab("params");
      else if (mine.kind === "market_edit" || mine.kind === "market_remove") setTab("draft");
      else if (mine.kind === "market_status" || mine.kind === "cancel_open" || mine.kind === "go_live")
        setTab("status");
    });
  }, [id]);

  async function changeStatus(next: string, pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setNote(t(problem));
    }
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/markets/status", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { market_id: id, status: next, reason })),
    });
    setNote(
      dualMessage(
        ok,
        status,
        body.code,
        t("action.recorded"),
        t("dual.wait"),
        t("markets.self"),
        body.code || t("kyc.forbidden")
      )
    );
    if (ok) {
      setConfirm("");
      await load();
    }
  }

  async function goLive(pending?: DualPending | null) {
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/assets/go-live", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { market_id: id })),
    });
    setNote(
      dualMessage(
        ok,
        status,
        body.code,
        t("action.recorded"),
        t("dual.wait"),
        t("markets.self"),
        body.code || t("kyc.forbidden")
      )
    );
    if (ok) await load();
  }

  async function cancelOpen(pending?: DualPending | null) {
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/markets/cancel-open", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { market_id: id })),
    });
    setNote(
      ok
        ? t("action.recorded")
        : dualMessage(
            false,
            status,
            body.code,
            t("action.recorded"),
            t("dual.wait"),
            t("markets.self"),
            body.code === "MARKET_NOT_HALTED" ? t("markets.needHalt") : body.code || t("kyc.forbidden")
          )
    );
    if (ok) await load();
  }

  async function insertParams(pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setNote(t(problem));
    }
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/markets/params", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          market_id: id,
          tick_size: tick,
          lot_size: lot,
          min_size: min,
          effective_at: toRfc3339(effective),
          reason,
        })
      ),
    });
    setNote(
      dualMessage(
        ok,
        status,
        body.code,
        t("action.recorded"),
        t("dual.wait"),
        t("markets.self"),
        body.code || t("kyc.forbidden")
      )
    );
    if (ok) await load();
  }

  async function insertCircuit() {
    const problem = reasonError(reason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/parameters/circuit", {
      method: "POST",
      body: JSON.stringify({
        market_id: id,
        band_bps: Number(band),
        window_seconds: Number(windowSec),
        effective_at: toRfc3339(effective),
        reason,
      }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) await load();
  }

  async function insertRisk() {
    const problem = reasonError(reason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/parameters/market-risk", {
      method: "POST",
      body: JSON.stringify({
        market_id: id,
        max_slippage_bps: Number(slip),
        effective_at: toRfc3339(effective),
        reason,
      }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) await load();
  }

  const mine = detail?.halted_by === staff?.staff_id;
  const haltedEnough = detail?.status === "halt" || bookHalted;
  const canDraft = Boolean(detail && (canLegal || canMarket) && detail.status === "pending_notice");
  const overview = detail
    ? [
        {
          id: "status",
          label: t("markets.col.status"),
          current: detail.status,
          when: "—",
        },
        {
          id: canDraft ? "draft" : "overview",
          label: t("markets.col.scope"),
          current: detail.investor_scope,
          when: "—",
        },
        {
          id: "params",
          label: t("markets.tick"),
          current: detail.tick_size,
          when: detail.param_history?.[0] ? formatWhen(detail.param_history[0].effective_at, locale) : "—",
        },
        {
          id: "params",
          label: t("markets.lot"),
          current: detail.lot_size,
          when: detail.param_history?.[0] ? formatWhen(detail.param_history[0].effective_at, locale) : "—",
        },
        {
          id: "params",
          label: t("markets.min"),
          current: detail.min_size,
          when: detail.param_history?.[0] ? formatWhen(detail.param_history[0].effective_at, locale) : "—",
        },
        {
          id: "circuit",
          label: t("markets.circuit"),
          current: detail.circuit ? `${detail.circuit.band_bps} bps / ${detail.circuit.window_seconds}s` : "—",
          when: detail.circuit ? formatWhen(detail.circuit.effective_at, locale) : "—",
        },
        {
          id: "risk",
          label: t("markets.slippage"),
          current: String(detail.max_slippage_bps),
          when: detail.risk_history?.[0] ? formatWhen(detail.risk_history[0].effective_at, locale) : "—",
        },
        {
          id: "overview",
          label: t("markets.fee"),
          current: detail.fee ? `${detail.fee.maker_fee_bps}/${detail.fee.taker_fee_bps}/${detail.fee.vat_bps}` : "—",
          when: detail.fee ? formatWhen(detail.fee.effective_at, locale) : "—",
        },
        {
          id: "status",
          label: t("markets.col.orders"),
          current: String(detail.open_orders),
          when: "—",
        },
        {
          id: "status",
          label: t("markets.col.haltedBy"),
          current: detail.halted_by ? shortId(detail.halted_by) : "—",
          when: "—",
        },
      ]
    : [];

  return (
    <Shell roles={["market", "legal"]}>
      <PageHeader title={detail?.id ?? id} hint={t("markets.detail")} />
      <p className="mb-3 text-sm">
        <Link href="/markets" className="text-brand">
          {t("markets.back")}
        </Link>
      </p>
      {!detail ? (
        <p className="text-sm text-text-dim">{t("markets.empty")}</p>
      ) : (
        <div className="space-y-4">
          {detail.listing_missing.length > 0 && (
            <Note tone="warn">
              {t("markets.missing")}: {detail.listing_missing.join(", ")}
            </Note>
          )}
          {detail.status === "delisted" && <Note>{t("markets.delistedStay")}</Note>}
          <TabBar
            tabs={[
              { id: "overview", label: t("desk.overview") },
              ...(canMarket ? [{ id: "status", label: t("desk.status") }] : []),
              { id: "params", label: t("desk.params") },
              { id: "circuit", label: t("markets.circuit") },
              { id: "risk", label: t("markets.slippage") },
              ...(canDraft ? [{ id: "draft", label: t("draft.marketTitle") }] : []),
            ]}
            value={tab}
            onChange={setTab}
          />
          {tab === "overview" && (
            <section>
              <p className="mb-3 text-sm text-text-dim">{t("markets.overviewHint")}</p>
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
                    {overview.map((row) => (
                      <tr key={row.label} className="border-b border-line last:border-0">
                        <td className={td}>{row.label}</td>
                        <td className={`${td} num`}>
                          {row.label === t("markets.col.status") ? (
                            <StatusBadge code={detail.status} empty="markets.empty" />
                          ) : row.label === t("markets.col.scope") ? (
                            <StatusBadge code={detail.investor_scope} empty="kyc.party.unknown" />
                          ) : (
                            row.current
                          )}
                        </td>
                        <td className={`${td} num text-text-dim`}>{row.when}</td>
                        <td className={td}>
                          {row.label === t("markets.fee") && canMarket ? (
                            <Link href="/fees" className="text-sm text-brand">
                              {t("desk.open")}
                            </Link>
                          ) : row.id === "status" && !canMarket ? null : row.id !== "overview" &&
                            row.label !== t("markets.fee") ? (
                            <button type="button" className="text-sm text-brand" onClick={() => setTab(row.id)}>
                              {t("desk.open")}
                            </button>
                          ) : null}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </Panel>
            </section>
          )}
          {tab === "draft" && canDraft && (
            <MarketDraftPanel
              key={[detail.id, detail.investor_scope, detail.tick_size, detail.lot_size, detail.min_size].join("|")}
              market={detail}
              onSaved={async (next) => {
                setNote(t("draft.saved"));
                if (next === detail.id) await load();
                else router.replace(marketHref(next));
              }}
              onRemoved={() => router.replace("/markets")}
              onStale={load}
            />
          )}
          {tab === "status" && canMarket && detail.status === "delisted" && <Note>{t("markets.delistedStay")}</Note>}
          {tab === "status" && canMarket && detail.status !== "delisted" && (
            <Panel className="space-y-3 p-4">
              <ReasonBox value={reason} onChange={setReason} />
              {detail.status === "trading" && (
                <div className="flex flex-wrap gap-2">
                  <Button type="button" variant="danger" onClick={() => void changeStatus("halt")}>
                    {t("markets.halt")}
                  </Button>
                  <Button type="button" onClick={() => void changeStatus("post_only")}>
                    {t("markets.postOnly")}
                  </Button>
                </div>
              )}
              {detail.status === "halt" && (
                <Button
                  type="button"
                  disabled={mine || !staff?.may_approve}
                  onClick={() => void changeStatus("trading")}
                >
                  {mine ? t("markets.stood") : t("markets.resume")}
                </Button>
              )}
              {detail.status === "pending_notice" && (
                <DualBlock
                  role="market"
                  kind={pilotOpen ? "go_live" : "market_status"}
                  target={pilotOpen ? id : `${id}:trading`}
                  confirmLabel={t("markets.goLive")}
                  disabled={!staff?.may_approve || detail.listing_missing.length > 0}
                  onConfirm={(pending) => void (pilotOpen ? goLive(pending) : changeStatus("trading", pending))}
                />
              )}
              {(detail.status === "trading" || detail.status === "halt") && (
                <>
                  <DualBlock
                    role="market"
                    kind="market_status"
                    target={`${id}:withdraw_only`}
                    showConfirm={false}
                    onPending={setStatusPending}
                  />
                  <ConfirmDestroy
                    expect={detail.id}
                    value={confirm}
                    onChange={setConfirm}
                    label={t("markets.withdrawOnly")}
                    disabled={!staff?.may_approve}
                    onConfirm={() => void changeStatus("withdraw_only", statusPending)}
                  />
                </>
              )}
              {detail.status === "withdraw_only" && (
                <>
                  <DualBlock
                    role="market"
                    kind="market_status"
                    target={`${id}:delisted`}
                    showConfirm={false}
                    onPending={setStatusPending}
                  />
                  <ConfirmDestroy
                    expect={detail.id}
                    value={confirm}
                    onChange={setConfirm}
                    label={t("markets.delist")}
                    disabled={!staff?.may_approve || (detail.open_orders > 0 && !confirmingSeat(statusPending))}
                    onConfirm={() => void changeStatus("delisted", statusPending)}
                  />
                </>
              )}
              <div>
                <DualBlock
                  role="market"
                  kind="cancel_open"
                  target={id}
                  confirmLabel={t("markets.cancelOpen")}
                  disabled={!staff?.may_approve || !haltedEnough}
                  onConfirm={(pending) => void cancelOpen(pending)}
                />
                {!haltedEnough && <p className="mt-2 text-sm text-text-dim">{t("markets.needHalt")}</p>}
              </div>
            </Panel>
          )}
          {tab === "params" && (
            <Panel className="space-y-3 p-4">
              <p className="text-sm font-medium">{t("desk.params")}</p>
              <p className="num text-sm">
                {t("risk.current")}: {detail.tick_size} / {detail.lot_size} / {detail.min_size}
              </p>
              <HistoryTable
                heads={[
                  t("markets.tick"),
                  t("markets.lot"),
                  t("markets.min"),
                  t("params.effective"),
                  t("markets.actor"),
                  t("risk.reason"),
                ]}
                rows={(detail.param_history ?? []).map((row) => [
                  row.tick_size,
                  row.lot_size,
                  row.min_size,
                  formatWhen(row.effective_at, locale),
                  row.actor_a ? shortId(row.actor_a) : "—",
                  row.reason || "—",
                ])}
              />
              {canMarket && (
                <>
                  <div className="grid gap-2 sm:grid-cols-2">
                    <label className="text-xs text-text-dim">
                      {t("markets.tick")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        value={tick}
                        onChange={(event) => setTick(event.target.value)}
                      />
                    </label>
                    <label className="text-xs text-text-dim">
                      {t("markets.lot")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        value={lot}
                        onChange={(event) => setLot(event.target.value)}
                      />
                    </label>
                    <label className="text-xs text-text-dim">
                      {t("markets.min")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        value={min}
                        onChange={(event) => setMin(event.target.value)}
                      />
                    </label>
                    <label className="text-xs text-text-dim">
                      {t("fees.effective")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        type="datetime-local"
                        value={effective}
                        onChange={(event) => setEffective(event.target.value)}
                      />
                    </label>
                  </div>
                  <ReasonBox value={reason} onChange={setReason} />
                  <DualBlock
                    role="market"
                    kind="market_params"
                    target={id}
                    reason={reason}
                    onReason={setReason}
                    confirmLabel={t("markets.params")}
                    disabled={!staff?.may_approve}
                    onConfirm={(pending) => void insertParams(pending)}
                  />
                </>
              )}
            </Panel>
          )}
          {tab === "circuit" && (
            <Panel className="space-y-3 p-4">
              <p className="text-sm font-medium">{t("markets.circuit")}</p>
              <p className="num text-sm">
                {t("risk.current")}:{" "}
                {detail.circuit
                  ? `${detail.circuit.band_bps} bps / ${detail.circuit.window_seconds}s · ${formatWhen(detail.circuit.effective_at, locale)}`
                  : "—"}
              </p>
              <HistoryTable
                heads={[t("risk.circuit.band"), t("risk.circuit.window"), t("params.effective"), t("markets.actor")]}
                rows={(detail.circuit_history ?? []).map((row) => [
                  String(row.band_bps),
                  String(row.window_seconds),
                  formatWhen(row.effective_at, locale),
                  row.created_by ? shortId(row.created_by) : "—",
                ])}
              />
              {canMarket && (
                <>
                  <div className="grid gap-2 sm:grid-cols-2">
                    <label className="text-xs text-text-dim">
                      {t("risk.circuit.band")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        value={band}
                        onChange={(event) => setBand(event.target.value)}
                      />
                    </label>
                    <label className="text-xs text-text-dim">
                      {t("risk.circuit.window")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        value={windowSec}
                        onChange={(event) => setWindowSec(event.target.value)}
                      />
                    </label>
                    <label className="text-xs text-text-dim">
                      {t("fees.effective")}
                      <input
                        className={cn(fieldClass, "mt-1")}
                        type="datetime-local"
                        value={effective}
                        onChange={(event) => setEffective(event.target.value)}
                      />
                    </label>
                  </div>
                  <ReasonBox value={reason} onChange={setReason} />
                  <Button type="button" disabled={!staff?.may_approve} onClick={() => void insertCircuit()}>
                    {t("markets.insertCircuit")}
                  </Button>
                </>
              )}
            </Panel>
          )}
          {tab === "risk" && (
            <Panel className="space-y-3 p-4">
              <p className="text-sm font-medium">{t("markets.slippage")}</p>
              <p className="num text-sm">
                {t("risk.current")}: {detail.max_slippage_bps}
              </p>
              <HistoryTable
                heads={[t("markets.slippage"), t("params.effective"), t("markets.actor")]}
                rows={(detail.risk_history ?? []).map((row) => [
                  String(row.max_slippage_bps),
                  formatWhen(row.effective_at, locale),
                  row.created_by ? shortId(row.created_by) : "—",
                ])}
              />
              {canMarket && (
                <>
                  <label className="text-xs text-text-dim">
                    {t("markets.slippage")}
                    <input
                      className={cn(fieldClass, "mt-1")}
                      value={slip}
                      onChange={(event) => setSlip(event.target.value)}
                    />
                  </label>
                  <label className="text-xs text-text-dim">
                    {t("fees.effective")}
                    <input
                      className={cn(fieldClass, "mt-1")}
                      type="datetime-local"
                      value={effective}
                      onChange={(event) => setEffective(event.target.value)}
                    />
                  </label>
                  <ReasonBox value={reason} onChange={setReason} />
                  <Button type="button" disabled={!staff?.may_approve} onClick={() => void insertRisk()}>
                    {t("markets.insertRisk")}
                  </Button>
                </>
              )}
            </Panel>
          )}
        </div>
      )}
      <Toast text={note} />
    </Shell>
  );
}
