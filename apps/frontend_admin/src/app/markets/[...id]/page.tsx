"use client";

import Link from "next/link";
import { useParams, useRouter } from "next/navigation";
import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { ConfirmDestroy, DualBlock, TabBar, Toast } from "@/components/desk";
import { MarketDraftPanel } from "@/components/draft";
import { Button, Note, PageHeader, Panel, StatusBadge, fieldClass } from "@/components/ui";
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
};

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
  const [tab, setTab] = useState("status");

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
          <Panel className="grid gap-3 p-4 sm:grid-cols-2">
            <p className="text-sm">
              {t("markets.col.status")} <StatusBadge code={detail.status} empty="markets.empty" />
            </p>
            <p className="text-sm">
              {t("markets.col.scope")} <StatusBadge code={detail.investor_scope} empty="kyc.party.unknown" />
            </p>
            <p className="num text-sm">
              {t("markets.tick")}: {detail.tick_size}
            </p>
            <p className="num text-sm">
              {t("markets.lot")}: {detail.lot_size}
            </p>
            <p className="num text-sm">
              {t("markets.min")}: {detail.min_size}
            </p>
            <p className="num text-sm">
              {t("markets.slippage")}: {detail.max_slippage_bps}
            </p>
            <p className="num text-sm">
              {t("markets.col.orders")}: {detail.open_orders}
            </p>
            <p className="num text-sm">
              {t("markets.col.haltedBy")}: {detail.halted_by ? shortId(detail.halted_by) : "—"}
            </p>
            <p className="text-sm">
              {t("markets.circuit")}:{" "}
              {detail.circuit
                ? `${detail.circuit.band_bps} bps / ${detail.circuit.window_seconds}s · ${formatWhen(detail.circuit.effective_at, locale)}`
                : "—"}
            </p>
            <p className="text-sm">
              {t("markets.fee")}:{" "}
              {detail.fee
                ? `${detail.fee.maker_fee_bps}/${detail.fee.taker_fee_bps}/${detail.fee.vat_bps} · ${formatWhen(detail.fee.effective_at, locale)}`
                : "—"}
            </p>
          </Panel>
          {detail.listing_missing.length > 0 && (
            <Note tone="warn">
              {t("markets.missing")}: {detail.listing_missing.join(", ")}
            </Note>
          )}
          {detail.status === "delisted" && <Note>{t("markets.delistedStay")}</Note>}
          {(canLegal || canMarket) && (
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
          <TabBar
            tabs={[
              { id: "status", label: t("desk.status") },
              ...(canMarket ? [{ id: "params", label: t("desk.params") }] : []),
            ]}
            value={tab}
            onChange={setTab}
          />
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
          {tab === "params" && canMarket && (
            <Panel className="space-y-3 p-4">
              <p className="text-sm font-medium">{t("markets.params")}</p>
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
              <DualBlock
                role="market"
                kind="market_params"
                target={id}
                confirmLabel={t("markets.params")}
                disabled={!staff?.may_approve}
                onConfirm={(pending) => void insertParams(pending)}
              />
              <p className="text-sm font-medium">{t("markets.insertCircuit")}</p>
              <div className="grid gap-2 sm:grid-cols-2">
                <input className={fieldClass} value={band} onChange={(event) => setBand(event.target.value)} />
                <input
                  className={fieldClass}
                  value={windowSec}
                  onChange={(event) => setWindowSec(event.target.value)}
                />
              </div>
              <Button type="button" disabled={!staff?.may_approve} onClick={() => void insertCircuit()}>
                {t("markets.insertCircuit")}
              </Button>
              <p className="text-sm font-medium">{t("markets.insertRisk")}</p>
              <input className={fieldClass} value={slip} onChange={(event) => setSlip(event.target.value)} />
              <Button type="button" disabled={!staff?.may_approve} onClick={() => void insertRisk()}>
                {t("markets.insertRisk")}
              </Button>
            </Panel>
          )}
        </div>
      )}
      <Toast text={note} />
    </Shell>
  );
}
