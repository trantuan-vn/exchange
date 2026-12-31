"use client";

import { useEffect, useState } from "react";
import { ConfirmDestroy, DualBlock } from "@/components/desk";
import { Note, Panel, fieldClass } from "@/components/ui";
import { confirmingSeat, dualBody, dualMessage, loadStaff, opsJson, reasonError, type DualPending } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type Translate = ReturnType<typeof useI18n>["t"];

const CUSTODY = ["asset_policies", "asset_controls", "chain_sources", "custody_addresses"];

function lockedText(blocker: string, t: Translate): string {
  if (blocker === "venue_quote") return t("draft.lockedQuote");
  if (blocker === "markets") return t("draft.lockedMarket");
  if (CUSTODY.includes(blocker)) return t("draft.lockedCustody");
  if (blocker === "listing_notices") return t("draft.lockedNotice");
  if (blocker === "fee_schedules" || blocker === "fee_proposals") return t("draft.lockedFee");
  return `${t("draft.lockedData")} ${blocker}`;
}

function errorText(code: string | undefined, invalid: string, t: Translate): string {
  if (code === "ASSET_IN_USE" || code === "MARKET_IN_USE") return t("draft.inUse");
  if (code === "ASSET_EXISTS") return t("draft.assetExists");
  if (code === "MARKET_EXISTS") return t("draft.marketExists");
  if (code === "INVALID_PARAMETER") return invalid;
  if (code === "SELF_APPROVAL") return t("markets.self");
  return code || t("kyc.forbidden");
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="text-xs text-text-dim">
      {label}
      <div className="mt-1">{children}</div>
    </label>
  );
}

function DraftFrame({
  title,
  lead,
  confirmKey,
  removeLabel,
  canSave,
  invalid,
  save,
  remove,
  saveKind,
  removeKind,
  target,
  onDone,
  onStale,
  className,
  children,
}: {
  title: string;
  lead: string;
  confirmKey: string;
  removeLabel: string;
  canSave: boolean;
  invalid: string;
  save: { path: string; body: Record<string, unknown> };
  remove: { path: string; body: Record<string, unknown> };
  saveKind: string;
  removeKind: string;
  target: string;
  onDone: (action: "save" | "remove", body: { ticker?: string; id?: string }) => void | Promise<void>;
  onStale: () => void | Promise<void>;
  className?: string;
  children: React.ReactNode;
}) {
  const { t } = useI18n();
  const staff = loadStaff();
  const [reason, setReason] = useState("");
  const [confirm, setConfirm] = useState("");
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
  const [pending, setPending] = useState<DualPending | null>(null);

  async function send(action: "save" | "remove") {
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setNote({ ok: false, text: t(problem) });
    }
    const call = action === "save" ? save : remove;
    setBusy(true);
    try {
      const { ok, status, body } = await opsJson<{ code?: string; ticker?: string; id?: string }>(call.path, {
        method: "POST",
        body: JSON.stringify(dualBody(pending, { ...call.body, reason: reason.trim() })),
      });
      if (ok) {
        setReason("");
        setConfirm("");
        setNote({ ok: true, text: t(action === "save" ? "draft.saved" : "draft.removed") });
        await onDone(action, body);
        return;
      }
      setNote({
        ok: false,
        text: dualMessage(
          false,
          status,
          body.code,
          t("draft.saved"),
          t("dual.wait"),
          t("markets.self"),
          errorText(body.code, invalid, t)
        ),
      });
      if (body.code === "ASSET_IN_USE" || body.code === "MARKET_IN_USE") await onStale();
    } finally {
      setBusy(false);
    }
  }

  return (
    <Panel className={cn("space-y-3 p-4", className)}>
      <p className="text-sm font-medium">{title}</p>
      <p className="text-sm text-text-dim">{lead}</p>
      {children}
      <DualBlock
        role="legal"
        peerRole="market"
        kind={saveKind}
        target={target}
        reason={reason}
        onReason={setReason}
        onPending={setPending}
        needReason
        confirmLabel={t("draft.save")}
        disabled={busy || !canSave}
        onConfirm={() => void send("save")}
      />
      <DualBlock
        role="legal"
        peerRole="market"
        kind={removeKind}
        target={target}
        showConfirm={false}
        onPending={setPending}
      />
      <ConfirmDestroy
        expect={confirmKey}
        value={confirm}
        onChange={setConfirm}
        label={removeLabel}
        disabled={busy || !staff?.may_approve}
        onConfirm={() => void send("remove")}
      />
      {note && <Note tone={note.ok ? "ok" : "danger"}>{note.text}</Note>}
    </Panel>
  );
}

type DraftAsset = { ticker: string; decimals: number; name: string };
type AssetDraft = { blocker: string | null; markets: string[] };

export function AssetDraftPanel({
  asset,
  revision,
  onSaved,
  onRemoved,
}: {
  asset: DraftAsset;
  revision: unknown;
  onSaved: (ticker: string) => Promise<void>;
  onRemoved: () => Promise<void>;
}) {
  const { t } = useI18n();
  const [draft, setDraft] = useState<AssetDraft | null>(null);
  const [ticker, setTicker] = useState(asset.ticker);
  const [decimals, setDecimals] = useState(String(asset.decimals));
  const [name, setName] = useState(asset.name);

  const path = `/ops/assets/${encodeURIComponent(asset.ticker)}/draft`;
  useEffect(() => {
    let live = true;
    void opsJson<AssetDraft>(path).then(({ ok, body }) => {
      if (live) setDraft(ok ? body : null);
    });
    return () => {
      live = false;
    };
  }, [path, revision]);

  if (!draft) return null;
  if (draft.blocker) {
    return (
      <div className="mb-4">
        <Note>{lockedText(draft.blocker, t)}</Note>
      </div>
    );
  }
  const valid =
    (ticker === asset.ticker || /^[A-Z0-9]{2,16}$/.test(ticker)) &&
    /^\d{1,2}$/.test(decimals) &&
    Number(decimals) <= 18 &&
    name.trim() !== "";
  const changed = ticker !== asset.ticker || Number(decimals) !== asset.decimals || name.trim() !== asset.name;

  return (
    <DraftFrame
      className="mb-4"
      title={`${t("draft.assetTitle")} · ${asset.ticker}`}
      lead={t("draft.assetLead")}
      confirmKey={asset.ticker}
      removeLabel={t("draft.removeAsset")}
      canSave={valid && changed}
      invalid={t("draft.assetInvalid")}
      save={{
        path: "/ops/assets/edit",
        body: { ticker: asset.ticker, new_ticker: ticker, decimals: Number(decimals), name: name.trim() },
      }}
      remove={{ path: "/ops/assets/remove", body: { ticker: asset.ticker } }}
      saveKind="asset_edit"
      removeKind="asset_remove"
      target={asset.ticker}
      onDone={(action, body) => (action === "save" ? onSaved(body.ticker ?? ticker) : onRemoved())}
      onStale={async () => {
        const { ok, body } = await opsJson<AssetDraft>(path);
        if (ok) setDraft(body);
      }}
    >
      {draft.markets.length > 0 && (
        <p className="text-sm">
          {t("draft.follows")} <span className="num font-medium">{draft.markets.join(", ")}</span>
        </p>
      )}
      <div className="grid gap-2 sm:grid-cols-3">
        <Field label={t("assets.ticker")}>
          <input
            className={fieldClass}
            maxLength={16}
            value={ticker}
            onChange={(event) => setTicker(event.target.value.toUpperCase())}
          />
        </Field>
        <Field label={t("assets.decimals")}>
          <input
            className={fieldClass}
            inputMode="numeric"
            value={decimals}
            onChange={(event) => setDecimals(event.target.value)}
          />
        </Field>
        <Field label={t("assets.name")}>
          <input
            className={fieldClass}
            maxLength={100}
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
        </Field>
      </div>
      {!valid && <p className="text-sm text-danger">{t("draft.assetInvalid")}</p>}
      {valid && draft.markets.length > 0 && Number(decimals) !== asset.decimals && (
        <Note tone="warn">{t("draft.decimalsHint")}</Note>
      )}
    </DraftFrame>
  );
}

type DraftMarket = {
  id: string;
  base?: string;
  quote?: string;
  status: string;
  investor_scope: string;
  tick_size: string;
  lot_size: string;
  min_size: string;
  draft_blocker?: string | null;
};

export function MarketDraftPanel({
  market,
  onSaved,
  onRemoved,
  onStale,
}: {
  market: DraftMarket;
  onSaved: (id: string) => Promise<void>;
  onRemoved: () => void;
  onStale: () => Promise<void>;
}) {
  const { t } = useI18n();
  const [base, setBase] = useState(market.base ?? "");
  const [scope, setScope] = useState(market.investor_scope);
  const [tick, setTick] = useState(market.tick_size);
  const [lot, setLot] = useState(market.lot_size);
  const [min, setMin] = useState(market.min_size);
  const [tokens, setTokens] = useState<string[]>([]);
  const editable = market.draft_blocker === null;

  useEffect(() => {
    if (!editable) return;
    void opsJson<{ assets?: { ticker: string }[] }>("/ops/assets").then(({ ok, body }) => {
      if (ok) setTokens((body.assets ?? []).map((row) => row.ticker));
    });
  }, [editable]);

  if (market.status !== "pending_notice" || market.draft_blocker === undefined) return null;
  if (market.draft_blocker !== null) return <Note>{lockedText(market.draft_blocker, t)}</Note>;

  const valid = [tick, lot, min].every((value) => /^\d+$/.test(value) && /[1-9]/.test(value));
  const changed =
    base !== market.base ||
    scope !== market.investor_scope ||
    tick !== market.tick_size ||
    lot !== market.lot_size ||
    min !== market.min_size;
  const choices = Array.from(new Set([base, ...tokens])).filter((code) => code && code !== market.quote);

  return (
    <DraftFrame
      title={t("draft.marketTitle")}
      lead={t("draft.marketLead")}
      confirmKey={market.id}
      removeLabel={t("draft.removeMarket")}
      canSave={valid && changed}
      invalid={t("draft.marketInvalid")}
      save={{
        path: "/ops/markets/edit",
        body: { market_id: market.id, base, tick_size: tick, lot_size: lot, min_size: min, investor_scope: scope },
      }}
      remove={{ path: "/ops/markets/remove", body: { market_id: market.id } }}
      saveKind="market_edit"
      removeKind="market_remove"
      target={market.id}
      onDone={(action, body) => (action === "save" ? onSaved(body.id ?? market.id) : onRemoved())}
      onStale={onStale}
    >
      <div className="grid gap-2 sm:grid-cols-2">
        <Field label={t("markets.base")}>
          <select className={fieldClass} value={base} onChange={(event) => setBase(event.target.value)}>
            {choices.map((code) => (
              <option key={code} value={code}>
                {code}/{market.quote}
              </option>
            ))}
          </select>
        </Field>
        <Field label={t("markets.scope")}>
          <select className={fieldClass} value={scope} onChange={(event) => setScope(event.target.value)}>
            <option value="any_verified">{t("status.any_verified")}</option>
            <option value="foreign_only">{t("status.foreign_only")}</option>
          </select>
        </Field>
        <Field label={t("markets.tick")}>
          <input className={fieldClass} inputMode="numeric" value={tick} onChange={(e) => setTick(e.target.value)} />
        </Field>
        <Field label={t("markets.lot")}>
          <input className={fieldClass} inputMode="numeric" value={lot} onChange={(e) => setLot(e.target.value)} />
        </Field>
        <Field label={t("markets.min")}>
          <input className={fieldClass} inputMode="numeric" value={min} onChange={(e) => setMin(e.target.value)} />
        </Field>
      </div>
      {!valid && <p className="text-sm text-danger">{t("draft.marketInvalid")}</p>}
    </DraftFrame>
  );
}
