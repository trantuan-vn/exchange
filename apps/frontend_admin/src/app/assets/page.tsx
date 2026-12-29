"use client";

import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { DualBlock, Toast } from "@/components/desk";
import { Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { hasRole, loadStaff, opsJson, reasonError } from "@/lib/ops";
import { formatWhen } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Asset = {
  ticker: string;
  decimals: number;
  name: string;
  credits_enabled: boolean | null;
  withdrawals_enabled: boolean | null;
  confirmations_credit: number | null;
  confirmations_final: number | null;
  dust_atoms: string | null;
  min_withdrawal_atoms: string | null;
  effective_at: string | null;
};
type Policy = {
  id: string;
  confirmations_credit: number;
  confirmations_final: number;
  dust_atoms: string;
  min_withdrawal_atoms: string;
  announced_at: string;
  effective_at: string;
  opening: boolean;
};
type VenueBank = {
  purpose: "client" | "fee_tax" | "house";
  last4: string | null;
  declared: boolean;
};
type VenueBanks = {
  accounts: VenueBank[];
  credits_enabled: boolean | null;
  withdrawals_enabled: boolean | null;
};
type CustodySource = { id: string; name: string };
type CustodyAddress = { id: string; tier: string; address: string; active: boolean };
type CustodySetup = {
  credits_enabled: boolean | null;
  withdrawals_enabled: boolean | null;
  min_sources: number;
  address_pattern: string | null;
  sources: CustodySource[];
  addresses: CustodyAddress[];
  missing: string[];
  ready: boolean;
  halted: boolean;
};

const CUSTODY_TIERS = ["hot", "warm", "cold", "treasury"] as const;

const BANK_PURPOSES = ["client", "fee_tax", "house"] as const;

function purposeKey(purpose: string) {
  if (purpose === "client") return "banks.client" as const;
  if (purpose === "fee_tax") return "banks.feeTax" as const;
  return "banks.house" as const;
}

function digitsOnly(value: string): string {
  return value.replace(/\D/g, "");
}

const emptyPolicy = {
  confirmations_credit: "3",
  confirmations_final: "6",
  dust_atoms: "0",
  min_withdrawal_atoms: "1",
  gas_atoms: "10",
  hot_per_tx: "1000000",
  hot_daily: "3000000",
  warm_per_tx: "10000000",
  warm_daily: "20000000",
  account_per_tx: "1000000000",
  account_daily: "1000000000",
  address_pattern: "^sim1[0-9a-f]{32}$",
};

function missingLabel(
  code: string,
  t: (key: "custody.needPolicy" | "custody.needSources" | "custody.hot" | "custody.cold" | "custody.treasury") => string
) {
  if (code === "policy") return t("custody.needPolicy");
  if (code === "sources") return t("custody.needSources");
  if (code === "hot") return t("custody.hot");
  if (code === "cold") return t("custody.cold");
  if (code === "treasury") return t("custody.treasury");
  return code;
}

function tierLabel(
  tier: string,
  t: (key: "custody.hot" | "custody.warm" | "custody.cold" | "custody.treasury") => string
) {
  if (tier === "hot") return t("custody.hot");
  if (tier === "warm") return t("custody.warm");
  if (tier === "cold") return t("custody.cold");
  if (tier === "treasury") return t("custody.treasury");
  return tier;
}

export default function AssetsPage() {
  const { t, locale } = useI18n();
  const staff = typeof window === "undefined" ? null : loadStaff();
  const canLegal = hasRole(staff, "legal");
  const canMarket = hasRole(staff, "market");
  const canRecon = hasRole(staff, "reconciliation");
  const [rows, setRows] = useState<Asset[]>([]);
  const [open, setOpen] = useState<string | null>(null);
  const [history, setHistory] = useState<Policy[]>([]);
  const [ticker, setTicker] = useState("");
  const [decimals, setDecimals] = useState("8");
  const [name, setName] = useState("");
  const [createB, setCreateB] = useState("");
  const [createReason, setCreateReason] = useState("");
  const [policy, setPolicy] = useState(emptyPolicy);
  const [opening, setOpening] = useState(true);
  const [memo, setMemo] = useState(false);
  const [policyB, setPolicyB] = useState("");
  const [policyReason, setPolicyReason] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const [banks, setBanks] = useState<VenueBanks | null>(null);
  const [bankPurpose, setBankPurpose] = useState<(typeof BANK_PURPOSES)[number]>("client");
  const [bankNumber, setBankNumber] = useState("");
  const [bankB, setBankB] = useState("");
  const [bankReason, setBankReason] = useState("");
  const [fiatReason, setFiatReason] = useState("");
  const [custody, setCustody] = useState<CustodySetup | null>(null);
  const [sourceName, setSourceName] = useState("");
  const [sourceB, setSourceB] = useState("");
  const [sourceReason, setSourceReason] = useState("");
  const [addrTier, setAddrTier] = useState<(typeof CUSTODY_TIERS)[number]>("hot");
  const [addrValue, setAddrValue] = useState("");
  const [addrB, setAddrB] = useState("");
  const [addrReason, setAddrReason] = useState("");
  const [custodyReason, setCustodyReason] = useState("");
  const vn = staff?.venue_id === "vn";
  const missingBanks = (banks?.accounts ?? []).filter((row) => !row.declared);
  const selectedBankPurpose =
    missingBanks.find((row) => row.purpose === bankPurpose)?.purpose ?? missingBanks[0]?.purpose;
  const fiatOpen = Boolean(banks?.credits_enabled && banks?.withdrawals_enabled);

  const load = useCallback(async () => {
    const { ok, body } = await opsJson<{ assets?: Asset[] }>("/ops/assets");
    setRows(ok ? (body.assets ?? []) : []);
    if (loadStaff()?.venue_id === "vn") {
      const next = await opsJson<VenueBanks>("/ops/venue/banks");
      setBanks(
        next.ok
          ? next.body
          : {
              accounts: BANK_PURPOSES.map((purpose) => ({ purpose, last4: null, declared: false })),
              credits_enabled: null,
              withdrawals_enabled: null,
            }
      );
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function show(next: string) {
    setOpen(next);
    const { ok, body } = await opsJson<{ policies?: Policy[] }>(`/ops/assets/${next}/policies`);
    setHistory(ok ? (body.policies ?? []) : []);
    if (next === "VND") {
      setCustody(null);
      return;
    }
    const setup = await opsJson<CustodySetup>(`/ops/assets/${next}/custody`);
    setCustody(setup.ok ? setup.body : null);
  }

  async function create() {
    const problem = reasonError(createReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets", {
      method: "POST",
      body: JSON.stringify({
        ticker,
        decimals: Number(decimals),
        name,
        actor_b: createB,
        reason: createReason,
      }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setTicker("");
      setName("");
      await load();
    }
  }

  async function insertPolicy() {
    if (!open) return;
    const problem = reasonError(policyReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets/policies", {
      method: "POST",
      body: JSON.stringify({
        token: open,
        ...policy,
        confirmations_credit: Number(policy.confirmations_credit),
        confirmations_final: Number(policy.confirmations_final),
        requires_memo: memo,
        opening,
        actor_b: policyB,
        reason: policyReason,
      }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      await show(open);
      await load();
    }
  }

  async function addSource() {
    if (!open) return;
    const problem = reasonError(sourceReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets/sources", {
      method: "POST",
      body: JSON.stringify({
        token: open,
        name: sourceName,
        actor_b: sourceB,
        reason: sourceReason,
      }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setSourceName("");
      setSourceReason("");
      await show(open);
    }
  }

  async function addAddress() {
    if (!open) return;
    const problem = reasonError(addrReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets/addresses", {
      method: "POST",
      body: JSON.stringify({
        token: open,
        tier: addrTier,
        address: addrValue,
        actor_b: addrB,
        reason: addrReason,
      }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setAddrValue("");
      setAddrReason("");
      await show(open);
    }
  }

  async function enableCustody() {
    if (!open) return;
    const problem = reasonError(custodyReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/assets/custody", {
      method: "POST",
      body: JSON.stringify({ token: open, reason: custodyReason }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setCustodyReason("");
      await show(open);
      await load();
    }
  }

  async function declareBank() {
    const problem = reasonError(bankReason);
    if (problem) return setNote(t(problem));
    const digits = digitsOnly(bankNumber);
    if (digits.length < 6 || digits.length > 20) return setNote(t("banks.digits"));
    const purpose = selectedBankPurpose;
    if (!purpose) return;
    const { ok, body } = await opsJson<{ code?: string }>("/ops/venue/banks", {
      method: "POST",
      body: JSON.stringify({
        purpose,
        account_number: digits,
        actor_b: bankB,
        reason: bankReason,
      }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setBankNumber("");
      setBankReason("");
      await load();
    }
  }

  async function enableFiat() {
    const problem = reasonError(fiatReason);
    if (problem) return setNote(t(problem));
    const { ok, body } = await opsJson<{ code?: string }>("/ops/venue/fiat", {
      method: "POST",
      body: JSON.stringify({ reason: fiatReason }),
    });
    setNote(ok ? t("action.recorded") : body.code || t("kyc.forbidden"));
    if (ok) {
      setFiatReason("");
      await load();
    }
  }

  return (
    <Shell roles={["market", "reconciliation", "legal"]}>
      <PageHeader title={t("nav.assets")} />
      {vn && banks && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">{t("banks.title")}</p>
          <p className="text-sm text-text-dim">{t("banks.lead")}</p>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-line">
                <th className={th}>{t("banks.purpose")}</th>
                <th className={th}>{t("banks.last4")}</th>
              </tr>
            </thead>
            <tbody>
              {BANK_PURPOSES.map((purpose) => {
                const row = banks.accounts.find((item) => item.purpose === purpose);
                return (
                  <tr key={purpose} className="border-b border-line last:border-0">
                    <td className={td}>{t(purposeKey(purpose))}</td>
                    <td className={`${td} num`}>{row?.declared ? `••••${row.last4 ?? ""}` : t("banks.missing")}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {canLegal && missingBanks.length > 0 && (
            <>
              <div className="grid gap-2 sm:grid-cols-2">
                <label className="text-xs text-text-dim">
                  {t("banks.purpose")}
                  <select
                    className={cn(fieldClass, "mt-1")}
                    value={selectedBankPurpose ?? ""}
                    onChange={(event) => setBankPurpose(event.target.value as (typeof BANK_PURPOSES)[number])}
                  >
                    {missingBanks.map((row) => (
                      <option key={row.purpose} value={row.purpose}>
                        {t(purposeKey(row.purpose))}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="text-xs text-text-dim">
                  {t("banks.number")}
                  <input
                    className={cn(fieldClass, "mt-1")}
                    inputMode="numeric"
                    autoComplete="off"
                    value={bankNumber}
                    onChange={(event) => setBankNumber(event.target.value)}
                  />
                </label>
              </div>
              <DualBlock
                role="legal"
                peerRole="legal"
                actorB={bankB}
                onActorB={setBankB}
                reason={bankReason}
                onReason={setBankReason}
                needReason
                confirmLabel={t("banks.declare")}
                disabled={!staff?.may_approve || digitsOnly(bankNumber).length < 6}
                onConfirm={() => void declareBank()}
              />
            </>
          )}
          {fiatOpen ? (
            <p className="text-sm text-ok">{t("banks.enabled")}</p>
          ) : missingBanks.length > 0 ? (
            <p className="text-sm text-text-dim">{t("banks.needThree")}</p>
          ) : hasRole(staff, "reconciliation") ? (
            <div className="space-y-3">
              <ReasonBox value={fiatReason} onChange={setFiatReason} />
              <Button type="button" disabled={!staff?.may_approve} onClick={() => void enableFiat()}>
                {t("banks.enable")}
              </Button>
            </div>
          ) : null}
        </Panel>
      )}
      {canLegal && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">{t("assets.create")}</p>
          <div className="grid gap-2 sm:grid-cols-3">
            <label className="text-xs text-text-dim">
              {t("assets.ticker")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={ticker}
                onChange={(event) => setTicker(event.target.value.toUpperCase())}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("assets.decimals")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={decimals}
                onChange={(event) => setDecimals(event.target.value)}
              />
            </label>
            <label className="text-xs text-text-dim">
              {t("assets.name")}
              <input
                className={cn(fieldClass, "mt-1")}
                value={name}
                onChange={(event) => setName(event.target.value)}
              />
            </label>
          </div>
          <DualBlock
            role="market"
            peerRole="market"
            actorB={createB}
            onActorB={setCreateB}
            reason={createReason}
            onReason={setCreateReason}
            needReason
            confirmLabel={t("assets.create")}
            disabled={!staff?.may_approve || !ticker || !name}
            onConfirm={() => void create()}
          />
        </Panel>
      )}
      <Panel className="mb-4">
        <table className="w-full min-w-[760px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("assets.ticker")}</th>
              <th className={th}>{t("assets.name")}</th>
              <th className={th}>{t("assets.credits")}</th>
              <th className={th}>{t("assets.withdrawals")}</th>
              <th className={`${th} text-right`}>{t("assets.dust")}</th>
              <th className={th}>{t("fees.effective")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={6}>{t("assets.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr
                key={row.ticker}
                className="cursor-pointer border-b border-line last:border-0"
                onClick={() => void show(row.ticker)}
              >
                <td className={`${td} font-medium`}>{row.ticker}</td>
                <td className={td}>{row.name}</td>
                <td className={td}>{row.credits_enabled ? t("assets.on") : t("assets.off")}</td>
                <td className={td}>{row.withdrawals_enabled ? t("assets.on") : t("assets.off")}</td>
                <td className={`${td} num text-right`}>{row.dust_atoms ?? "—"}</td>
                <td className={td}>{formatWhen(row.effective_at, locale)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      {open && (
        <Panel className="mb-4 space-y-3 p-4">
          <p className="text-sm font-medium">
            {t("assets.history")} · {open}
          </p>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-line">
                <th className={th}>{t("assets.confirmCredit")}</th>
                <th className={th}>{t("assets.confirmFinal")}</th>
                <th className={th}>{t("assets.dust")}</th>
                <th className={th}>{t("fees.effective")}</th>
              </tr>
            </thead>
            <tbody>
              {history.length === 0 && <EmptyRow colSpan={4}>{t("assets.empty")}</EmptyRow>}
              {history.map((row) => (
                <tr key={row.id} className="border-b border-line last:border-0">
                  <td className={`${td} num`}>{row.confirmations_credit}</td>
                  <td className={`${td} num`}>{row.confirmations_final}</td>
                  <td className={`${td} num`}>{row.dust_atoms}</td>
                  <td className={td}>{formatWhen(row.effective_at, locale)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {canMarket && (
            <>
              <p className="text-sm font-medium">{t("assets.policy")}</p>
              <div className="grid gap-2 sm:grid-cols-2">
                {(
                  [
                    ["confirmations_credit", "assets.confirmCredit"],
                    ["confirmations_final", "assets.confirmFinal"],
                    ["dust_atoms", "assets.dust"],
                    ["min_withdrawal_atoms", "assets.minWd"],
                    ["gas_atoms", "assets.gas"],
                    ["hot_per_tx", "assets.hotTx"],
                    ["hot_daily", "assets.hotDaily"],
                    ["warm_per_tx", "assets.warmTx"],
                    ["warm_daily", "assets.warmDaily"],
                    ["account_per_tx", "assets.acctTx"],
                    ["account_daily", "assets.acctDaily"],
                    ["address_pattern", "assets.pattern"],
                  ] as const
                ).map(([key, label]) => (
                  <label key={key} className="text-xs text-text-dim">
                    {t(label)}
                    <input
                      className={cn(fieldClass, "mt-1")}
                      value={policy[key]}
                      onChange={(event) => setPolicy((current) => ({ ...current, [key]: event.target.value }))}
                    />
                  </label>
                ))}
              </div>
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={opening} onChange={(event) => setOpening(event.target.checked)} />
                {t("assets.opening")}
              </label>
              <label className="flex items-center gap-2 text-sm">
                <input type="checkbox" checked={memo} onChange={(event) => setMemo(event.target.checked)} />
                {t("assets.memo")}
              </label>
              <DualBlock
                role="reconciliation"
                peerRole="reconciliation"
                actorB={policyB}
                onActorB={setPolicyB}
                reason={policyReason}
                onReason={setPolicyReason}
                needReason
                confirmLabel={t("assets.policy")}
                disabled={!staff?.may_approve}
                onConfirm={() => void insertPolicy()}
              />
            </>
          )}
        </Panel>
      )}
      {open && open !== "VND" && custody && (
        <Panel className="mb-4 space-y-4 p-4">
          <div>
            <p className="text-sm font-medium">
              {t("custody.title")} · {open}
            </p>
            <p className="mt-1 text-sm text-text-dim">{t("custody.lead")}</p>
            {custody.address_pattern && (
              <p className="mt-1 text-xs text-text-dim">
                {t("assets.pattern")}: <span className="num">{custody.address_pattern}</span>
              </p>
            )}
          </div>
          <div>
            <p className="text-sm font-medium">{t("custody.sources")}</p>
            <table className="mt-2 w-full text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("custody.sourceName")}</th>
                </tr>
              </thead>
              <tbody>
                {custody.sources.length === 0 && <EmptyRow colSpan={1}>{t("custody.sourcesEmpty")}</EmptyRow>}
                {custody.sources.map((row) => (
                  <tr key={row.id} className="border-b border-line last:border-0">
                    <td className={td}>{row.name}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {canMarket && (
              <div className="mt-3 space-y-3">
                <label className="text-xs text-text-dim">
                  {t("custody.sourceName")}
                  <input
                    className={cn(fieldClass, "mt-1")}
                    value={sourceName}
                    onChange={(event) => setSourceName(event.target.value)}
                  />
                </label>
                <DualBlock
                  role="reconciliation"
                  peerRole="reconciliation"
                  actorB={sourceB}
                  onActorB={setSourceB}
                  reason={sourceReason}
                  onReason={setSourceReason}
                  needReason
                  confirmLabel={t("custody.addSource")}
                  disabled={!staff?.may_approve || !sourceName.trim()}
                  onConfirm={() => void addSource()}
                />
              </div>
            )}
          </div>
          <div>
            <p className="text-sm font-medium">{t("custody.addresses")}</p>
            <table className="mt-2 w-full text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("custody.tier")}</th>
                  <th className={th}>{t("custody.address")}</th>
                </tr>
              </thead>
              <tbody>
                {custody.addresses.length === 0 && <EmptyRow colSpan={2}>{t("custody.addressesEmpty")}</EmptyRow>}
                {custody.addresses.map((row) => (
                  <tr key={row.id} className="border-b border-line last:border-0">
                    <td className={td}>{tierLabel(row.tier, t)}</td>
                    <td className={`${td} num`}>{row.address}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {canMarket && (
              <div className="mt-3 space-y-3">
                <div className="grid gap-2 sm:grid-cols-2">
                  <label className="text-xs text-text-dim">
                    {t("custody.tier")}
                    <select
                      className={cn(fieldClass, "mt-1")}
                      value={addrTier}
                      onChange={(event) => setAddrTier(event.target.value as (typeof CUSTODY_TIERS)[number])}
                    >
                      {CUSTODY_TIERS.map((tier) => (
                        <option key={tier} value={tier}>
                          {tierLabel(tier, t)}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="text-xs text-text-dim">
                    {t("custody.address")}
                    <input
                      className={cn(fieldClass, "mt-1")}
                      value={addrValue}
                      onChange={(event) => setAddrValue(event.target.value)}
                    />
                  </label>
                </div>
                <DualBlock
                  role="reconciliation"
                  peerRole="reconciliation"
                  actorB={addrB}
                  onActorB={setAddrB}
                  reason={addrReason}
                  onReason={setAddrReason}
                  needReason
                  confirmLabel={t("custody.addAddress")}
                  disabled={!staff?.may_approve || !addrValue.trim()}
                  onConfirm={() => void addAddress()}
                />
              </div>
            )}
          </div>
          {custody.credits_enabled && custody.withdrawals_enabled ? (
            <p className="text-sm text-ok">{t("custody.enabled")}</p>
          ) : custody.halted ? (
            <p className="text-sm text-warn">{t("custody.halted")}</p>
          ) : custody.ready ? (
            <p className="text-sm text-ok">{t("custody.ready")}</p>
          ) : (
            <p className="text-sm text-text-dim">
              {t("custody.missing")}: {custody.missing.map((code) => missingLabel(code, t)).join(", ")}
            </p>
          )}
          {canRecon && !custody.credits_enabled && !custody.halted && (
            <div className="space-y-3">
              <ReasonBox value={custodyReason} onChange={setCustodyReason} />
              <Button
                type="button"
                disabled={!staff?.may_approve || !custody.ready}
                onClick={() => void enableCustody()}
              >
                {t("custody.enable")}
              </Button>
            </div>
          )}
        </Panel>
      )}
      <Toast text={note} />
    </Shell>
  );
}
