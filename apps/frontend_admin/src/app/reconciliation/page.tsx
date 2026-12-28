"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { ConfirmDestroy, DualBlock, Toast } from "@/components/desk";
import { Badge, Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { loadStaff, opsJson } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Row = {
  token: string;
  chain_or_bank: string;
  book: string;
  gap: string;
  clean: boolean;
  at: string;
  withdrawals_enabled: boolean | null;
};
type Sweep = { id: string; kind: string; amount: string; status: string; reference: string };
type Pool = { token: string; owed_to_house: string };

export default function ReconciliationPage() {
  const { t } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const [sweeps, setSweeps] = useState<Sweep[]>([]);
  const [pool, setPool] = useState<Pool[]>([]);
  const [house, setHouse] = useState(false);
  const [token, setToken] = useState("");
  const [actorB, setActorB] = useState("");
  const [confirm, setConfirm] = useState("");
  const [kind, setKind] = useState("fee");
  const [amount, setAmount] = useState("");
  const [sweepB, setSweepB] = useState("");
  const [poolToken, setPoolToken] = useState("");
  const [poolAmount, setPoolAmount] = useState("");
  const [poolDir, setPoolDir] = useState("to_house");
  const [poolB, setPoolB] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();

  async function load() {
    const recon = await opsJson<{ rows?: Row[] }>("/ops/reconciliation");
    setRows(recon.ok ? (recon.body.rows ?? []) : []);
    const sweepBody = await opsJson<{ sweeps?: Sweep[] }>("/ops/sweeps");
    setSweeps(sweepBody.ok ? (sweepBody.body.sweeps ?? []) : []);
    const poolBody = await opsJson<{ positions?: Pool[] }>("/ops/pool");
    if (poolBody.ok) {
      setPool(poolBody.body.positions ?? []);
      setHouse(true);
    } else {
      setHouse(false);
    }
  }

  useEffect(() => {
    void load();
  }, []);

  const selected = rows.find((row) => row.token === token) ?? rows.find((row) => row.withdrawals_enabled === false);
  const canClear = Boolean(selected && selected.clean && selected.withdrawals_enabled === false && staff?.may_approve);
  const blockReason = !selected
    ? t("recon.empty")
    : !selected.clean
      ? t("recon.clearNeedClean")
      : selected.withdrawals_enabled
        ? t("recon.clearNeedOff")
        : null;

  async function clearHalt() {
    if (!selected) return;
    const { ok, body } = await opsJson<{ code?: string }>("/ops/halts/clear", {
      method: "POST",
      body: JSON.stringify({ token: selected.token, actor_b: actorB }),
    });
    setMessage(ok ? t("action.recorded") : body.code === "SELF_APPROVAL" ? t("kyc.self") : t("recon.clearNeedClean"));
    if (ok) {
      setConfirm("");
      setActorB("");
      await load();
    }
  }

  async function askSweep() {
    const { ok, body } = await opsJson<{ code?: string }>("/ops/sweeps", {
      method: "POST",
      body: JSON.stringify({ kind, amount, actor_b: sweepB }),
    });
    setMessage(ok ? t("action.recorded") : body.code === "SELF_APPROVAL" ? t("kyc.self") : t("kyc.forbidden"));
    if (ok) await load();
  }

  async function askPool() {
    const { ok } = await opsJson("/ops/pool", {
      method: "POST",
      body: JSON.stringify({ token: poolToken, amount: poolAmount, direction: poolDir, actor_b: poolB }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
    if (ok) await load();
  }

  return (
    <Shell role="reconciliation">
      <PageHeader title={t("nav.recon")} />
      <Panel>
        <table className="w-full min-w-[640px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("recon.col.token")}</th>
              <th className={`${th} text-right`}>{t("recon.col.book")}</th>
              <th className={`${th} text-right`}>{t("recon.col.external")}</th>
              <th className={`${th} text-right`}>{t("recon.col.gap")}</th>
              <th className={th}>{t("recon.col.state")}</th>
              <th className={th}>{t("recon.col.withdrawals")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={6}>{t("recon.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr
                key={row.token}
                className={cn("cursor-pointer border-b border-line last:border-0", !row.clean && "bg-danger/10")}
                onClick={() => setToken(row.token)}
              >
                <td className={`${td} font-medium`}>{row.token}</td>
                <td className={`${td} num text-right`}>{row.book}</td>
                <td className={`${td} num text-right`}>{row.chain_or_bank}</td>
                <td className={cn(td, "num text-right", !row.clean && "text-danger")}>{row.gap}</td>
                <td className={td}>
                  <Badge tone={row.clean ? "ok" : "danger"}>{row.clean ? t("recon.clean") : t("recon.gap")}</Badge>
                </td>
                <td className={td}>
                  <Badge tone={row.withdrawals_enabled ? "ok" : "danger"}>
                    {row.withdrawals_enabled ? t("recon.on") : t("recon.off")}
                  </Badge>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <div className="mt-4 max-w-lg space-y-3">
        <p className="text-sm font-medium">{t("recon.clear")}</p>
        {blockReason && <p className="text-sm text-warn">{blockReason}</p>}
        <DualBlock
          role="reconciliation"
          actorB={actorB}
          onActorB={setActorB}
          disabled={!canClear}
          showConfirm={false}
        />
        <ConfirmDestroy
          expect={selected?.token ?? "NGAT"}
          value={confirm}
          onChange={setConfirm}
          label={t("recon.clear")}
          disabled={!canClear || !actorB}
          onConfirm={() => void clearHalt()}
        />
      </div>
      <h2 className="mb-1 mt-6 text-lg font-medium tracking-tight">{t("recon.sweeps")}</h2>
      <p className="mb-3 text-sm text-text-dim">{t("recon.sweepsHint")}</p>
      <Panel>
        <table className="w-full min-w-[640px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("recon.col.kind")}</th>
              <th className={`${th} text-right`}>{t("recon.col.amount")}</th>
              <th className={th}>{t("recon.col.status")}</th>
              <th className={th}>{t("recon.col.ref")}</th>
            </tr>
          </thead>
          <tbody>
            {sweeps.length === 0 && <EmptyRow colSpan={4}>{t("recon.sweepsEmpty")}</EmptyRow>}
            {sweeps.map((row) => (
              <tr key={row.id} className="border-b border-line last:border-0">
                <td className={td}>{row.kind}</td>
                <td className={`${td} num text-right`}>{row.amount}</td>
                <td className={td}>{row.status}</td>
                <td className={`${td} num text-text-dim`}>{row.reference}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <div className="mt-4 max-w-lg space-y-3">
        <select className={fieldClass} value={kind} onChange={(event) => setKind(event.target.value)}>
          <option value="fee">fee</option>
          <option value="tax">tax</option>
        </select>
        <input
          className={fieldClass}
          value={amount}
          onChange={(event) => setAmount(event.target.value)}
          placeholder={t("recon.col.amount")}
        />
        <DualBlock
          role="reconciliation"
          actorB={sweepB}
          onActorB={setSweepB}
          disabled={!staff?.may_approve}
          onConfirm={() => void askSweep()}
          confirmLabel={t("recon.sweepAsk")}
        />
      </div>
      {house && (
        <div className="mt-6 max-w-lg space-y-3">
          <h2 className="text-lg font-medium">{t("recon.pool")}</h2>
          <ul className="text-sm">
            {pool.map((row) => (
              <li key={row.token} className="num">
                {row.token} {row.owed_to_house}
              </li>
            ))}
          </ul>
          <input
            className={fieldClass}
            value={poolToken}
            onChange={(event) => setPoolToken(event.target.value)}
            placeholder={t("recon.col.token")}
          />
          <input
            className={fieldClass}
            value={poolAmount}
            onChange={(event) => setPoolAmount(event.target.value)}
            placeholder={t("recon.col.amount")}
          />
          <select className={fieldClass} value={poolDir} onChange={(event) => setPoolDir(event.target.value)}>
            <option value="to_house">to_house</option>
            <option value="to_pool">to_pool</option>
          </select>
          <DualBlock
            role="reconciliation"
            actorB={poolB}
            onActorB={setPoolB}
            disabled={!staff?.may_approve}
            onConfirm={() => void askPool()}
            confirmLabel={t("recon.pool")}
          />
        </div>
      )}
      {!staff?.may_approve && <p className="mt-3 text-sm text-warn">{t("header.cooloff")}</p>}
      <Toast text={message} />
    </Shell>
  );
}
