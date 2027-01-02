"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { ConfirmDestroy, DualBlock, TabBar, Toast } from "@/components/desk";
import { Badge, Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { UnmatchedFiat } from "@/components/UnmatchedFiat";
import { confirmingSeat, dualBody, dualMessage, loadStaff, opsJson, type DualPending } from "@/lib/ops";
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
  const [confirm, setConfirm] = useState("");
  const [kind, setKind] = useState("fee");
  const [amount, setAmount] = useState("");
  const [poolToken, setPoolToken] = useState("");
  const [poolAmount, setPoolAmount] = useState("");
  const [poolDir, setPoolDir] = useState("to_house");
  const [message, setMessage] = useState<string | null>(null);
  const [clearPending, setClearPending] = useState<DualPending | null>(null);
  const [tab, setTab] = useState("book");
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
    void opsJson<{ open?: DualPending[] }>("/ops/dual").then((body) => {
      const waiting = body.ok ? (body.body.open ?? []) : [];
      const clear = waiting.find((item) => item.kind === "halt_clear");
      if (clear?.target) {
        setToken(clear.target);
        setTab("book");
      }
      const sweep = waiting.find((item) => item.kind === "sweep");
      if (sweep?.target) {
        const [nextKind, nextAmount] = sweep.target.split(":");
        if (nextKind) setKind(nextKind);
        if (nextAmount) setAmount(nextAmount);
        setTab("sweeps");
      }
      const poolSweep = waiting.find((item) => item.kind === "pool_sweep");
      if (poolSweep?.target) {
        const [nextToken, nextAmount, nextDir] = poolSweep.target.split(":");
        if (nextToken) setPoolToken(nextToken);
        if (nextAmount) setPoolAmount(nextAmount);
        if (nextDir) setPoolDir(nextDir);
        setTab("pool");
      }
    });
  }, []);

  const selected = rows.find((row) => row.token === token) ?? rows.find((row) => row.withdrawals_enabled === false);
  const canClear = Boolean(
    staff?.may_approve &&
      (confirmingSeat(clearPending) || (selected && selected.clean && selected.withdrawals_enabled === false))
  );
  const blockReason = !selected
    ? t("recon.empty")
    : !selected.clean
      ? t("recon.clearNeedClean")
      : selected.withdrawals_enabled
        ? t("recon.clearNeedOff")
        : null;

  async function clearHalt(pending?: DualPending | null) {
    if (!selected && !pending?.payload) return;
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/halts/clear", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { token: selected?.token })),
    });
    setMessage(
      dualMessage(ok, status, body.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("recon.clearNeedClean"))
    );
    if (ok) {
      setConfirm("");
      await load();
    }
  }

  async function askSweep(pending?: DualPending | null) {
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/sweeps", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { kind, amount })),
    });
    setMessage(
      dualMessage(ok, status, body.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
    if (ok) await load();
  }

  async function askPool(pending?: DualPending | null) {
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/pool", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { token: poolToken, amount: poolAmount, direction: poolDir })),
    });
    setMessage(
      dualMessage(ok, status, body.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
    if (ok) await load();
  }

  return (
    <Shell role="reconciliation">
      <PageHeader title={t("nav.recon")} />
      <TabBar
        tabs={[
          { id: "book", label: t("nav.recon") },
          { id: "unmatched", label: t("desk.unmatched") },
          { id: "sweeps", label: t("desk.sweeps") },
          ...(house ? [{ id: "pool", label: t("desk.pool") }] : []),
        ]}
        value={tab}
        onChange={setTab}
      />
      {tab === "book" && (
        <>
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
              kind="halt_clear"
              target={selected?.token ?? ""}
              disabled={!canClear}
              showConfirm={false}
              onPending={setClearPending}
            />
            <ConfirmDestroy
              expect={selected?.token ?? "NGAT"}
              value={confirm}
              onChange={setConfirm}
              label={t("recon.clear")}
              disabled={!canClear}
              onConfirm={() => void clearHalt(clearPending)}
            />
          </div>
        </>
      )}
      {tab === "unmatched" && <UnmatchedFiat canAct onDone={setMessage} />}
      {tab === "sweeps" && (
        <>
          <h2 className="mb-1 text-lg font-medium tracking-tight">{t("recon.sweeps")}</h2>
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
              kind="sweep"
              target={`${kind}:${amount}`}
              disabled={!staff?.may_approve}
              onConfirm={(pending) => void askSweep(pending)}
              confirmLabel={t("recon.sweepAsk")}
            />
          </div>
        </>
      )}
      {tab === "pool" && house && (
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
            kind="pool_sweep"
            target={`${poolToken}:${poolAmount}:${poolDir}`}
            disabled={!staff?.may_approve}
            onConfirm={(pending) => void askPool(pending)}
            confirmLabel={t("recon.pool")}
          />
        </div>
      )}
      {!staff?.may_approve && <p className="mt-3 text-sm text-warn">{t("header.cooloff")}</p>}
      <Toast text={message} />
    </Shell>
  );
}
