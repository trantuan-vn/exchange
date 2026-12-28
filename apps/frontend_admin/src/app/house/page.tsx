"use client";

import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DualBlock, Toast } from "@/components/desk";
import { EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { hasRole, loadStaff, localInputValue, opsJson, reasonError, toRfc3339 } from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type House = {
  house_account_id?: string | null;
  limits?: Array<{ token: string; orders_per_second: number; max_atoms: string; effective_at: string }>;
  positions?: Array<{ token: string; available: string; locked: string }>;
  pool_owed?: Array<{ token: string; owed_to_house: string }>;
  house_dominance_open?: number;
};

export default function HousePage() {
  const { t, locale } = useI18n();
  const staff = typeof window === "undefined" ? null : loadStaff();
  const [body, setBody] = useState<House | null>(null);
  const [closed, setClosed] = useState(false);
  const [token, setToken] = useState("");
  const [ops, setOps] = useState("1");
  const [max, setMax] = useState("");
  const [actorB, setActorB] = useState("");
  const [reason, setReason] = useState("");
  const [effective, setEffective] = useState(localInputValue());
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(async () => {
    const { ok, status, body: next } = await opsJson<House>("/ops/house");
    if (status === 404) {
      setClosed(true);
      setBody(null);
      return;
    }
    setClosed(false);
    setBody(ok ? next : null);
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function insertLimits() {
    const problem = reasonError(reason);
    if (problem) return setMessage(t(problem));
    const at = toRfc3339(effective);
    if (new Date(at).getTime() < Date.now() - 60_000) return setMessage(t("risk.past"));
    const { ok, body: next } = await opsJson<{ code?: string }>("/ops/parameters/house-limits", {
      method: "POST",
      body: JSON.stringify({
        token,
        orders_per_second: Number(ops),
        max_atoms: max,
        effective_at: at,
        actor_b: actorB,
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

  return (
    <Shell roles={["market", "reconciliation", "legal"]}>
      <PageHeader title={t("nav.house")} hint={t("house.lead")} />
      {closed ? (
        <p className="text-sm">{t("house.closed")}</p>
      ) : (
        <div className="space-y-4">
          {typeof body?.house_dominance_open === "number" && (
            <p className="text-sm">
              {t("house.dominance")} <span className="num">{body.house_dominance_open}</span>
            </p>
          )}
          <section>
            <h2 className="mb-2 text-sm">{t("house.limits")}</h2>
            <Panel>
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-line">
                    <th className={th}>{t("assets.ticker")}</th>
                    <th className={th}>{t("risk.house.ops")}</th>
                    <th className={`${th} text-right`}>{t("risk.house.max")}</th>
                    <th className={th}>{t("params.effective")}</th>
                  </tr>
                </thead>
                <tbody>
                  {(body?.limits ?? []).length === 0 && <EmptyRow colSpan={4}>—</EmptyRow>}
                  {(body?.limits ?? []).map((row) => (
                    <tr key={row.token} className="border-b border-line last:border-0">
                      <td className={td}>{row.token}</td>
                      <td className={`${td} num`}>{row.orders_per_second}</td>
                      <td className={`${td} num text-right`}>{row.max_atoms}</td>
                      <td className={`${td} num text-text-dim`}>{formatWhen(row.effective_at, locale)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </Panel>
          </section>
          <section>
            <h2 className="mb-2 text-sm">{t("house.positions")}</h2>
            <Panel>
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-line">
                    <th className={th}>{t("assets.ticker")}</th>
                    <th className={`${th} text-right`}>{t("house.available")}</th>
                    <th className={`${th} text-right`}>{t("house.locked")}</th>
                  </tr>
                </thead>
                <tbody>
                  {(body?.positions ?? []).length === 0 && <EmptyRow colSpan={3}>—</EmptyRow>}
                  {(body?.positions ?? []).map((row) => (
                    <tr key={row.token} className="border-b border-line last:border-0">
                      <td className={td}>{row.token}</td>
                      <td className={`${td} num text-right`}>{row.available}</td>
                      <td className={`${td} num text-right`}>{row.locked}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </Panel>
          </section>
          <section>
            <h2 className="mb-2 text-sm">{t("house.pool")}</h2>
            <Panel>
              <table className="w-full text-sm">
                <thead>
                  <tr className="border-b border-line">
                    <th className={th}>{t("assets.ticker")}</th>
                    <th className={`${th} text-right`}>pool_owed</th>
                  </tr>
                </thead>
                <tbody>
                  {(body?.pool_owed ?? []).length === 0 && <EmptyRow colSpan={2}>—</EmptyRow>}
                  {(body?.pool_owed ?? []).map((row) => (
                    <tr key={row.token} className="border-b border-line last:border-0">
                      <td className={td}>{row.token}</td>
                      <td className={`${td} num text-right`}>{row.owed_to_house}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </Panel>
          </section>
          {hasRole(staff, "market") && (
            <Panel className="space-y-3 p-4">
              <h2 className="text-sm">{t("house.insert")}</h2>
              <div className="grid gap-2 sm:grid-cols-3">
                <label className="text-xs text-text-dim">
                  {t("assets.ticker")}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={token}
                    onChange={(event) => setToken(event.target.value.toUpperCase())}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("risk.house.ops")}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={ops}
                    onChange={(event) => setOps(event.target.value)}
                  />
                </label>
                <label className="text-xs text-text-dim">
                  {t("risk.house.max")}
                  <input
                    className={`${fieldClass} mt-1`}
                    value={max}
                    onChange={(event) => setMax(event.target.value)}
                  />
                </label>
              </div>
              <label className="block text-xs text-text-dim">
                {t("params.effective")}
                <input
                  type="datetime-local"
                  className={`${fieldClass} mt-1`}
                  value={effective}
                  onChange={(event) => setEffective(event.target.value)}
                />
              </label>
              <ReasonBox value={reason} onChange={setReason} />
              <DualBlock
                role="market"
                peerRole="reconciliation"
                actorB={actorB}
                onActorB={setActorB}
                disabled={!staff?.may_approve || !token}
                confirmLabel={t("house.insert")}
                onConfirm={() => void insertLimits()}
              />
            </Panel>
          )}
        </div>
      )}
      <Toast text={message} />
    </Shell>
  );
}
