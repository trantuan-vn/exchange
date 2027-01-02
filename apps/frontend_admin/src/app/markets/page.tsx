"use client";

import Link from "next/link";
import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { ConfirmDestroy, DualBlock, FilterBar, FilterField, TabBar, Toast } from "@/components/desk";
import { Button, EmptyRow, Note, PageHeader, Panel, StatusBadge, fieldClass, td, th } from "@/components/ui";
import {
  confirmingSeat,
  dualBody,
  dualMessage,
  hasRole,
  loadStaff,
  marketHref,
  opsJson,
  reasonError,
  type DualPending,
} from "@/lib/ops";
import { shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Market = { id: string; status: string; investor_scope: string; halted_by: string | null; open_orders: number };

export default function MarketsPage() {
  const { t } = useI18n();
  const [markets, setMarkets] = useState<Market[]>([]);
  const [halted, setHalted] = useState(false);
  const [statusFilter, setStatusFilter] = useState("");
  const [reason, setReason] = useState("");
  const [impact, setImpact] = useState(true);
  const [confirm, setConfirm] = useState("");
  const [base, setBase] = useState("");
  const [tick, setTick] = useState("1");
  const [lot, setLot] = useState("1");
  const [min, setMin] = useState("1");
  const [scope, setScope] = useState("any_verified");
  const [createReason, setCreateReason] = useState("");
  const [blocked, setBlocked] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [haltPending, setHaltPending] = useState<DualPending | null>(null);
  const [tab, setTab] = useState("list");
  const staff = typeof window === "undefined" ? null : loadStaff();
  const canMarket = hasRole(staff, "market");
  const canLegal = hasRole(staff, "legal");
  const canRecon = hasRole(staff, "reconciliation");

  const load = useCallback(async () => {
    const { ok, body } = await opsJson<{ markets?: Market[]; trading_halted?: boolean }>("/ops/markets");
    setMarkets(ok ? (body.markets ?? []) : []);
    setHalted(Boolean(body.trading_halted));
    const risk = await opsJson<{ go_live_blocked?: string | null }>("/ops/risk/today");
    setBlocked(risk.ok ? (risk.body.go_live_blocked ?? null) : null);
  }, []);

  useEffect(() => {
    const status = new URLSearchParams(window.location.search).get("status");
    if (status) setStatusFilter(status);
  }, []);

  useEffect(() => {
    void load();
    void opsJson<{ open?: DualPending[] }>("/ops/dual?kind=market_create").then((body) => {
      const row = body.ok ? (body.body.open ?? [])[0] : undefined;
      if (row?.target) setBase(row.target);
    });
  }, [load]);

  async function status(market: Market, next: string) {
    const problem = reasonError(reason);
    if (problem) return setNote(t(problem));
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/markets/status", {
      method: "POST",
      body: JSON.stringify({ market_id: market.id, status: next, reason }),
    });
    setNote(
      dualMessage(
        ok,
        status,
        body.code,
        t("markets.recorded"),
        t("dual.wait"),
        t("markets.self"),
        body.code || t("kyc.forbidden")
      )
    );
    if (ok) await load();
  }

  async function haltBook(pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setNote(t(problem));
    }
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/book/halt", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { customer_impact: impact, reason })),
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

  async function resumeBook(pending?: DualPending | null) {
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/book/resume", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, {})),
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

  async function createMarket(pending?: DualPending | null) {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(createReason);
      if (problem) return setNote(t(problem));
    }
    const { ok, status, body } = await opsJson<{ code?: string; id?: string }>("/ops/markets", {
      method: "POST",
      body: JSON.stringify(
        dualBody(pending, {
          base,
          quote: staff?.venue_id === "vn" ? "VND" : undefined,
          tick_size: tick,
          lot_size: lot,
          min_size: min,
          investor_scope: scope,
          reason: createReason,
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
    if (ok) {
      setBase("");
      await load();
    }
  }

  const rows = markets.filter((market) => !statusFilter || market.status === statusFilter);

  return (
    <Shell roles={["market", "legal", "reconciliation"]}>
      <PageHeader title={t("nav.markets")} />
      <div className="mb-4 flex items-start gap-3 rounded-lg border border-line bg-surface px-4 py-3">
        <span className={cn("mt-1.5 h-2 w-2 shrink-0 rounded-full", halted ? "bg-danger" : "bg-ok")} />
        <p className="text-sm">{halted ? t("markets.bookHalted") : t("markets.bookOpen")}</p>
      </div>
      {blocked === "FILING_OVERDUE" && (
        <div className="mb-3">
          <Note tone="warn">{t("markets.blocked.filing")}</Note>
        </div>
      )}
      {blocked === "PREVIOUS_ASSET_OPEN" && (
        <div className="mb-3">
          <Note tone="warn">{t("markets.blocked.previous")}</Note>
        </div>
      )}
      <TabBar
        tabs={[
          { id: "list", label: t("desk.list") },
          ...(canMarket || (canRecon && halted) ? [{ id: "halt", label: t("desk.halt") }] : []),
          ...(canLegal || canMarket ? [{ id: "create", label: t("desk.create") }] : []),
        ]}
        value={tab}
        onChange={setTab}
      />
      {tab === "halt" && (canMarket || (canRecon && halted)) && (
        <Panel className="mb-4 space-y-3 p-4">
          <ReasonBox value={reason} onChange={setReason} />
          {!halted ? (
            <>
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={impact} onChange={(event) => setImpact(event.target.checked)} />
                {impact ? t("markets.impact") : t("markets.noImpact")}
              </label>
              <DualBlock
                role="market"
                kind="book_halt"
                target={staff?.venue_id ?? "vn"}
                showConfirm={false}
                onPending={setHaltPending}
              />
              <ConfirmDestroy
                expect="NGAT"
                value={confirm}
                onChange={setConfirm}
                label={t("markets.bookHalt")}
                disabled={!staff?.may_approve}
                onConfirm={() => void haltBook(haltPending)}
              />
            </>
          ) : (
            <DualBlock
              role="market"
              peerRole="reconciliation"
              kind="book_resume"
              target={staff?.venue_id ?? "vn"}
              confirmLabel={t("markets.bookResume")}
              disabled={!staff?.may_approve}
              onConfirm={(pending) => void resumeBook(pending)}
            />
          )}
        </Panel>
      )}
      {tab === "create" && (canLegal || canMarket) && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">{t("markets.create")}</p>
          <div className="grid gap-2 sm:grid-cols-2">
            <label className="text-xs text-text-dim">
              {t("markets.base")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={base}
                onChange={(event) => setBase(event.target.value.toUpperCase())}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("markets.scope")}
              <select
                className={cn(fieldClass, "mt-1")}
                value={scope}
                onChange={(event) => setScope(event.target.value)}
              >
                <option value="any_verified">{t("status.any_verified")}</option>
                <option value="foreign_only">{t("status.foreign_only")}</option>
              </select>
            </label>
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
              <input className={cn(fieldClass, "mt-1")} value={lot} onChange={(event) => setLot(event.target.value)} />
            </label>
            <label className="text-xs text-text-dim">
              {t("markets.min")}
              <input className={cn(fieldClass, "mt-1")} value={min} onChange={(event) => setMin(event.target.value)} />
            </label>
          </div>
          <DualBlock
            role="legal"
            peerRole="market"
            kind="market_create"
            target={base}
            reason={createReason}
            onReason={setCreateReason}
            needReason
            confirmLabel={t("markets.create")}
            disabled={!staff?.may_approve || !base}
            onConfirm={(pending) => void createMarket(pending)}
          />
        </Panel>
      )}
      {tab === "list" && (
        <>
          <FilterBar>
            <FilterField label={t("markets.filter")}>
              <select
                className={fieldClass}
                value={statusFilter}
                onChange={(event) => setStatusFilter(event.target.value)}
              >
                <option value="">{t("list.all")}</option>
                {["pending_notice", "trading", "post_only", "halt", "withdraw_only", "delisted"].map((code) => (
                  <option key={code} value={code}>
                    {code}
                  </option>
                ))}
              </select>
            </FilterField>
          </FilterBar>
          <Panel>
            <table className="w-full min-w-[760px] text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("markets.col.pair")}</th>
                  <th className={th}>{t("markets.col.status")}</th>
                  <th className={th}>{t("markets.col.scope")}</th>
                  <th className={`${th} text-right`}>{t("markets.col.orders")}</th>
                  <th className={th}>{t("markets.col.haltedBy")}</th>
                  <th className={th} />
                </tr>
              </thead>
              <tbody>
                {rows.length === 0 && <EmptyRow colSpan={6}>{t("markets.empty")}</EmptyRow>}
                {rows.map((market) => {
                  const mine = market.halted_by === staff?.staff_id;
                  return (
                    <tr key={market.id} className="border-b border-line last:border-0">
                      <td className={`${td} num font-medium`}>
                        <Link href={marketHref(market.id)} className="text-brand">
                          {market.id}
                        </Link>
                      </td>
                      <td className={td}>
                        <StatusBadge code={market.status} empty="markets.empty" />
                      </td>
                      <td className={td}>
                        <StatusBadge code={market.investor_scope} empty="kyc.party.unknown" />
                      </td>
                      <td className={`${td} num text-right`}>{market.open_orders}</td>
                      <td className={`${td} num text-text-dim`}>
                        {market.halted_by ? shortId(market.halted_by) : "—"}
                      </td>
                      <td className={td}>
                        {canMarket && market.status === "trading" && (
                          <Button type="button" variant="danger" onClick={() => void status(market, "halt")}>
                            {t("markets.halt")}
                          </Button>
                        )}
                        {canMarket && market.status === "halt" && (
                          <Button
                            type="button"
                            disabled={mine || !staff?.may_approve}
                            onClick={() => void status(market, "trading")}
                          >
                            {mine ? t("markets.stood") : t("markets.resume")}
                          </Button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </Panel>
        </>
      )}
      <Toast text={note} />
    </Shell>
  );
}
