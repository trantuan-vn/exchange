"use client";

import { useCallback, useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { TabBar, Toast } from "@/components/desk";
import { Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { loadStaff, localInputValue, opsJson, toRfc3339 } from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Proposal = {
  id: string;
  market_id: string | null;
  maker_fee_bps: number;
  taker_fee_bps: number;
  vat_bps: number;
  announced_at: string;
  effective_at: string;
  proposer_id: string;
  approver_id: string | null;
  fee_schedule_id: string | null;
};
type Schedule = {
  id: string;
  market_id: string | null;
  maker_fee_bps: number;
  taker_fee_bps: number;
  vat_bps: number;
  announced_at: string;
  effective_at: string;
  opening: boolean;
};

export default function FeesPage() {
  const { t, locale } = useI18n();
  const staff = typeof window === "undefined" ? null : loadStaff();
  const [proposals, setProposals] = useState<Proposal[]>([]);
  const [schedules, setSchedules] = useState<Schedule[]>([]);
  const [market, setMarket] = useState("");
  const [maker, setMaker] = useState("10");
  const [taker, setTaker] = useState("10");
  const [vat, setVat] = useState("0");
  const [announced, setAnnounced] = useState(localInputValue());
  const [effective, setEffective] = useState(localInputValue(new Date(Date.now() + 30 * 24 * 60 * 60 * 1000)));
  const [note, setNote] = useState<string | null>(null);
  const [tab, setTab] = useState("live");

  const load = useCallback(async () => {
    const { ok, body } = await opsJson<{ proposals?: Proposal[]; schedules?: Schedule[] }>("/ops/fees");
    setProposals(ok ? (body.proposals ?? []) : []);
    setSchedules(ok ? (body.schedules ?? []) : []);
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function propose() {
    const start = new Date(announced).getTime();
    const end = new Date(effective).getTime();
    if (!(end >= start + 30 * 24 * 60 * 60 * 1000)) {
      setNote(t("fees.window"));
      return;
    }
    const { ok, body } = await opsJson<{ code?: string }>("/ops/fees/propose", {
      method: "POST",
      body: JSON.stringify({
        market_id: market.trim() || null,
        maker_fee_bps: Number(maker),
        taker_fee_bps: Number(taker),
        vat_bps: Number(vat),
        announced_at: toRfc3339(announced),
        effective_at: toRfc3339(effective),
      }),
    });
    setNote(
      ok ? t("action.recorded") : body.code === "FEE_WINDOW" ? t("fees.window") : body.code || t("kyc.forbidden")
    );
    if (ok) await load();
  }

  async function approve(row: Proposal) {
    const { ok, body } = await opsJson<{ code?: string }>("/ops/fees/approve", {
      method: "POST",
      body: JSON.stringify({ id: row.id }),
    });
    setNote(
      ok ? t("action.recorded") : body.code === "SELF_APPROVAL" ? t("fees.self") : body.code || t("kyc.forbidden")
    );
    if (ok) await load();
  }

  return (
    <Shell role="market">
      <PageHeader title={t("nav.fees")} />
      <TabBar
        tabs={[
          { id: "live", label: t("desk.live") },
          { id: "pending", label: t("desk.pending") },
          { id: "propose", label: t("desk.propose") },
        ]}
        value={tab}
        onChange={setTab}
      />
      {tab === "propose" && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">{t("fees.propose")}</p>
          <div className="grid gap-2 sm:grid-cols-2">
            <label className="text-xs text-text-dim">
              {t("fees.market")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={market}
                onChange={(event) => setMarket(event.target.value)}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("fees.maker")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={maker}
                onChange={(event) => setMaker(event.target.value)}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("fees.taker")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={taker}
                onChange={(event) => setTaker(event.target.value)}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("fees.vat")}
              <input className={cn(fieldClass, "mt-1")} value={vat} onChange={(event) => setVat(event.target.value)} />
            </label>
            <label className="text-xs text-text-dim">
              {t("fees.announced")}
              <input
                className={cn(fieldClass, "mt-1")}
                type="datetime-local"
                value={announced}
                onChange={(event) => setAnnounced(event.target.value)}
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
          <Button type="button" disabled={!staff?.may_approve} onClick={() => void propose()}>
            {t("fees.propose")}
          </Button>
        </Panel>
      )}
      {tab === "pending" && (
        <>
          <PageHeader title={t("fees.pending")} />
          <Panel className="mb-4">
            <table className="w-full min-w-[760px] text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("fees.market")}</th>
                  <th className={`${th} text-right`}>{t("fees.maker")}</th>
                  <th className={`${th} text-right`}>{t("fees.taker")}</th>
                  <th className={th}>{t("fees.effective")}</th>
                  <th className={th} />
                </tr>
              </thead>
              <tbody>
                {proposals.filter((row) => !row.fee_schedule_id).length === 0 && (
                  <EmptyRow colSpan={5}>{t("fees.empty")}</EmptyRow>
                )}
                {proposals
                  .filter((row) => !row.fee_schedule_id)
                  .map((row) => {
                    const mine = row.proposer_id === staff?.staff_id;
                    return (
                      <tr key={row.id} className="border-b border-line last:border-0">
                        <td className={td}>{row.market_id ?? t("fees.venue")}</td>
                        <td className={`${td} num text-right`}>{row.maker_fee_bps}</td>
                        <td className={`${td} num text-right`}>{row.taker_fee_bps}</td>
                        <td className={td}>{formatWhen(row.effective_at, locale)}</td>
                        <td className={td}>
                          <Button
                            type="button"
                            disabled={mine || !staff?.may_approve}
                            onClick={() => void approve(row)}
                          >
                            {mine ? t("fees.self") : t("fees.approve")}
                          </Button>
                        </td>
                      </tr>
                    );
                  })}
              </tbody>
            </table>
          </Panel>
        </>
      )}
      {tab === "live" && (
        <>
          <PageHeader title={t("fees.live")} />
          <Panel>
            <table className="w-full min-w-[760px] text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("fees.market")}</th>
                  <th className={`${th} text-right`}>{t("fees.maker")}</th>
                  <th className={`${th} text-right`}>{t("fees.taker")}</th>
                  <th className={`${th} text-right`}>{t("fees.vat")}</th>
                  <th className={th}>{t("fees.announced")}</th>
                  <th className={th}>{t("fees.effective")}</th>
                </tr>
              </thead>
              <tbody>
                {schedules.length === 0 && <EmptyRow colSpan={6}>{t("fees.liveEmpty")}</EmptyRow>}
                {schedules.map((row) => (
                  <tr key={row.id} className="border-b border-line last:border-0">
                    <td className={td}>
                      {row.market_id ?? t("fees.venue")}
                      {row.opening ? ` · ${shortId(row.id)}` : ""}
                    </td>
                    <td className={`${td} num text-right`}>{row.maker_fee_bps}</td>
                    <td className={`${td} num text-right`}>{row.taker_fee_bps}</td>
                    <td className={`${td} num text-right`}>{row.vat_bps}</td>
                    <td className={td}>{formatWhen(row.announced_at, locale)}</td>
                    <td className={td}>{formatWhen(row.effective_at, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Panel>
        </>
      )}
      <Toast text={note} />
    </Shell>
  );
}
