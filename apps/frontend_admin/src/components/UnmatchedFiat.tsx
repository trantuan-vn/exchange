"use client";

import { useEffect, useState } from "react";
import { DualBlock } from "@/components/desk";
import { EmptyRow, Panel, td, th } from "@/components/ui";
import { confirmingSeat, dualBody, dualWaiting, loadStaff, opsJson, type DualPending } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";

export type UnmatchedLine = {
  id: string;
  bank_ref: string;
  amount: string;
  narrative: string;
  status: string;
  last4: string | null;
  counterparty_name: string | null;
  suggested_account_id: string | null;
  can_rematch: boolean;
  can_refund: boolean;
  block_reason: string | null;
};

export function UnmatchedFiat({ canAct, onDone }: { canAct: boolean; onDone?: (message: string) => void }) {
  const { t } = useI18n();
  const [lines, setLines] = useState<UnmatchedLine[]>([]);
  const [selected, setSelected] = useState("");
  const [reason, setReason] = useState("");
  const [kind, setKind] = useState("fiat_unmatched_rematch");
  const staff = typeof window === "undefined" ? null : loadStaff();
  const [pending, setPending] = useState<DualPending | null>(null);
  const mine = Boolean(pending && staff?.staff_id === pending.actor_a);

  async function load() {
    const body = await opsJson<{ lines?: UnmatchedLine[] }>("/ops/fiat/unmatched");
    setLines(body.ok ? (body.body.lines ?? []) : []);
  }

  useEffect(() => {
    void load();
    void opsJson<{ open?: DualPending[] }>("/ops/dual").then((body) => {
      const row = (body.body.open ?? []).find(
        (item) => item.kind === "fiat_unmatched_rematch" || item.kind === "fiat_unmatched_refund"
      );
      if (row?.target) {
        setSelected(row.target);
        setKind(row.kind ?? "fiat_unmatched_rematch");
        if (row.reason) setReason(row.reason);
      }
    });
  }, []);

  useEffect(() => {
    if (!selected) return;
    void (async () => {
      const rematch = await opsJson<{ pending?: unknown }>(
        `/ops/dual?kind=fiat_unmatched_rematch&target=${encodeURIComponent(selected)}`
      );
      if (rematch.ok && rematch.body.pending) {
        setKind("fiat_unmatched_rematch");
        return;
      }
      const refund = await opsJson<{ pending?: unknown }>(
        `/ops/dual?kind=fiat_unmatched_refund&target=${encodeURIComponent(selected)}`
      );
      if (refund.ok && refund.body.pending) setKind("fiat_unmatched_refund");
    })();
  }, [selected]);

  const current = lines.find((line) => line.id === selected) ?? null;

  async function act(path: "/ops/fiat/unmatched/rematch" | "/ops/fiat/unmatched/refund") {
    if (!current) return;
    setKind(path.endsWith("refund") ? "fiat_unmatched_refund" : "fiat_unmatched_rematch");
    const { ok, status, body } = await opsJson<{ code?: string }>(path, {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { statement_line_id: current.id, reason })),
    });
    const text = ok
      ? t("action.recorded")
      : dualWaiting(status, body.code)
        ? t("dual.wait")
        : body.code === "SELF_APPROVAL"
          ? t("kyc.self")
          : t("kyc.forbidden");
    onDone?.(text);
    if (ok) {
      setSelected("");
      setReason("");
      await load();
    }
  }

  return (
    <div className="mt-6">
      <h2 className="mb-1 text-lg font-medium tracking-tight">{t("recon.unmatched")}</h2>
      <p className="mb-3 text-sm text-text-dim">{canAct ? t("recon.unmatchedHint") : t("recon.unmatchedRead")}</p>
      <Panel>
        <table className="w-full min-w-[720px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("recon.col.ref")}</th>
              <th className={`${th} text-right`}>{t("recon.col.amount")}</th>
              <th className={th}>{t("recon.col.narrative")}</th>
              <th className={th}>{t("recon.col.account")}</th>
              <th className={th}>{t("recon.col.holder")}</th>
              <th className={th}>{t("recon.col.status")}</th>
            </tr>
          </thead>
          <tbody>
            {lines.length === 0 && <EmptyRow colSpan={6}>{t("recon.unmatchedEmpty")}</EmptyRow>}
            {lines.map((line) => (
              <tr
                key={line.id}
                className={`border-b border-line last:border-0 ${canAct ? "cursor-pointer" : ""} ${selected === line.id ? "bg-surface-2" : ""}`}
                onClick={() => canAct && setSelected(line.id)}
              >
                <td className={`${td} num`}>{line.bank_ref}</td>
                <td className={`${td} num text-right`}>{line.amount}</td>
                <td className={td}>{line.narrative}</td>
                <td className={`${td} num`}>{line.last4 ? `••••${line.last4}` : "—"}</td>
                <td className={td}>{line.counterparty_name ?? "—"}</td>
                <td className={td}>{line.status}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      {canAct && current && (
        <div className="mt-4 max-w-lg space-y-3">
          <p className="text-sm">
            {current.bank_ref} · {current.amount} · {current.narrative}
          </p>
          {current.block_reason === "name_or_account" && (
            <p className="text-sm text-warn">{t("recon.unmatchedNoOwner")}</p>
          )}
          {current.block_reason === "credits_disabled" && (
            <p className="text-sm text-warn">{t("recon.unmatchedCreditsOff")}</p>
          )}
          {current.status === "returning" && <p className="text-sm text-warn">{t("recon.unmatchedReturning")}</p>}
          <DualBlock
            role="reconciliation"
            kind={kind}
            target={current.id}
            reason={reason}
            onReason={setReason}
            onPending={setPending}
            needReason
            disabled={!staff?.may_approve || current.status !== "unmatched"}
            showConfirm={false}
          />
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className="rounded-md bg-brand px-3 py-2 text-sm text-canvas disabled:opacity-40"
              disabled={
                (!current.can_rematch && !confirmingSeat(pending)) ||
                (reason.trim().length < 1 && !confirmingSeat(pending)) ||
                !staff?.may_approve ||
                mine
              }
              onClick={() => void act("/ops/fiat/unmatched/rematch")}
            >
              {t("recon.rematch")}
            </button>
            <button
              type="button"
              className="rounded-md border border-line px-3 py-2 text-sm disabled:opacity-40"
              disabled={
                (!current.can_refund && !confirmingSeat(pending)) ||
                (reason.trim().length < 1 && !confirmingSeat(pending)) ||
                !staff?.may_approve ||
                mine
              }
              onClick={() => void act("/ops/fiat/unmatched/refund")}
            >
              {t("recon.refund")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
