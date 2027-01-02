"use client";

import { useEffect, useState } from "react";
import { ReasonBox } from "@/components/Shell";
import { Button, fieldClass } from "@/components/ui";
import { hasRole, loadStaff, opsJson, type DualPending } from "@/lib/ops";
import { formatWhen, roleKey, roleLabel } from "@/lib/labels";
import { isKey, useI18n, type Key } from "@/lib/i18n";
import { cn } from "@/lib/utils";

const HIDDEN_PAYLOAD = new Set(["reason", "credential", "credential_sealed", "credential_set"]);

const FIELD_LABEL: Record<string, Key> = {
  vnd_per_usd_numerator: "params.fx.num",
  vnd_per_usd_denominator: "params.fx.den",
  vnd_numerator: "params.price.num",
  vnd_denominator: "params.price.den",
  token: "assets.ticker",
  travel_rule_usd_cents: "params.travel.cents",
  withholding_bps: "params.tax.bps",
  rounding: "params.tax.rounding",
  effective_at: "params.effective",
  enabled: "params.risk.bots",
  max_order_quote: "params.risk.order",
  max_open_orders: "params.risk.open",
  max_orders_per_minute: "params.risk.perMinute",
  max_daily_loss_quote: "params.risk.dailyLoss",
  price_band_bps: "params.risk.band",
};

function payloadText(value: unknown, locale: string, t: (key: Key) => string): string {
  if (typeof value === "boolean") return value ? t("params.on") : t("params.off");
  if (typeof value === "number") return String(value);
  if (typeof value === "string") {
    if (/^\d{4}-\d{2}-\d{2}T/.test(value)) return formatWhen(value, locale === "en" ? "en" : "vi");
    return value;
  }
  if (value == null) return "—";
  return JSON.stringify(value);
}

export function dualKindLabel(kind: string | undefined, t: (key: Key) => string): string {
  if (!kind) return t("dual.queue");
  const key = `dual.kind.${kind}`;
  return isKey(key) ? t(key) : kind;
}

export function DualPayload({ payload }: { payload?: Record<string, unknown> | null }) {
  const { t, locale } = useI18n();
  if (!payload) return null;
  const rows = Object.entries(payload).filter(
    ([key, value]) => !HIDDEN_PAYLOAD.has(key) && value !== null && value !== undefined && value !== ""
  );
  if (rows.length === 0) return null;
  return (
    <dl className="space-y-1 rounded-md border border-line bg-surface px-3 py-2 text-sm">
      <p className="text-xs text-text-dim">{t("dual.proposed")}</p>
      {rows.map(([key, value]) => {
        const labelKey = FIELD_LABEL[key] ?? (`dual.field.${key}` as Key);
        const label = FIELD_LABEL[key] ? t(FIELD_LABEL[key]) : isKey(labelKey) ? t(labelKey) : key;
        const shown =
          key === "role" && typeof value === "string"
            ? roleLabel(value, t)
            : key === "action" && value === "grant"
              ? t("staff.grant")
              : key === "action" && value === "revoke"
                ? t("staff.revoke")
                : payloadText(value, locale, t);
        return (
          <div key={key} className="flex justify-between gap-3">
            <dt className="text-text-dim">{label}</dt>
            <dd className="num text-right">{shown}</dd>
          </div>
        );
      })}
    </dl>
  );
}

export function TabBar({
  tabs,
  value,
  onChange,
}: {
  tabs: { id: string; label: string }[];
  value: string;
  onChange: (id: string) => void;
}) {
  return (
    <div className="mb-4 flex flex-wrap gap-1 border-b border-line pb-2">
      {tabs.map((tab) => (
        <button
          key={tab.id}
          type="button"
          className={cn(
            "rounded-md px-3 py-1.5 text-sm",
            value === tab.id ? "bg-surface-2 text-text" : "text-text-dim hover:bg-surface-2 hover:text-text"
          )}
          onClick={() => onChange(tab.id)}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
}

export function FilterBar({ children }: { children: React.ReactNode }) {
  return <div className="mb-3 flex flex-wrap items-end gap-2">{children}</div>;
}

export function FilterField({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="block min-w-[140px] text-xs text-text-dim">
      {label}
      <div className="mt-1">{children}</div>
    </label>
  );
}

export function Drawer({
  title,
  onClose,
  children,
}: {
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}) {
  const { t } = useI18n();
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="fixed inset-0 z-40 flex justify-end bg-canvas/70 md:bg-canvas/40">
      <button type="button" className="hidden flex-1 md:block" aria-label={t("action.close")} onClick={onClose} />
      <aside className="flex h-full w-full max-w-xl flex-col border-l border-line bg-surface shadow-none md:max-w-lg">
        <header className="flex h-12 items-center justify-between border-b border-line px-4">
          <h2 className="text-sm font-medium">{title}</h2>
          <Button type="button" variant="ghost" onClick={onClose}>
            {t("action.close")}
          </Button>
        </header>
        <div className="flex-1 overflow-y-auto p-4">{children}</div>
      </aside>
    </div>
  );
}

export function DualBlock({
  role,
  peerRole,
  kind,
  target,
  reason,
  onReason,
  onPending,
  needReason = false,
  disabled = false,
  confirmLabel,
  onConfirm,
  showConfirm = true,
}: {
  role: string;
  peerRole?: string;
  kind: string;
  target: string;
  reason?: string;
  onReason?: (value: string) => void;
  onPending?: (pending: DualPending | null) => void;
  needReason?: boolean;
  disabled?: boolean;
  confirmLabel?: string;
  onConfirm?: (pending: DualPending | null) => void;
  showConfirm?: boolean;
}) {
  const { t } = useI18n();
  const staff = loadStaff();
  const [pending, setPending] = useState<DualPending | null>(null);
  const second = peerRole ?? role;
  useEffect(() => {
    if (!kind) {
      setPending(null);
      onPending?.(null);
      return;
    }
    let live = true;
    const load = () => {
      const path = target
        ? `/ops/dual?kind=${encodeURIComponent(kind)}&target=${encodeURIComponent(target)}`
        : `/ops/dual?kind=${encodeURIComponent(kind)}`;
      void opsJson<{ pending?: DualPending | null; open?: DualPending[] }>(path).then((body) => {
        if (!live) return;
        const listed = body.ok ? (body.body.open ?? []) : [];
        const matched = body.ok ? (body.body.pending ?? null) : null;
        const next =
          matched ??
          listed.find((row) => !target || row.target === target) ??
          listed.find((row) => Boolean(target) && Boolean(row.target?.startsWith(target))) ??
          (!target ? (listed[0] ?? null) : null);
        setPending(next);
        onPending?.(next);
        if (next?.reason && onReason && !(reason ?? "").trim()) onReason(next.reason);
      });
    };
    load();
    const timer = window.setInterval(load, 2000);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  }, [kind, target, onReason, onPending, reason]);
  const roleLabel = roleKey(second);
  const mine = Boolean(pending && staff?.staff_id === pending.actor_a);
  const confirmSecond = Boolean(pending && staff && staff.staff_id !== pending.actor_a);
  const seatRole = confirmSecond ? second : role;
  const canSeat = hasRole(staff, seatRole);
  return (
    <div className="space-y-3 rounded-md border border-line bg-canvas p-3">
      <p className="text-sm font-medium">{t("dual.title")}</p>
      <div className="grid gap-2 text-sm sm:grid-cols-2">
        <div className="rounded-md border border-line bg-surface px-3 py-2">
          <p className="text-xs text-text-dim">{t("dual.seat1")}</p>
          <p>{pending ? t("dual.locked") : staff?.display_name}</p>
          <p className="text-xs text-text-dim">{pending ? t("dual.locked") : t("dual.seat1")}</p>
        </div>
        <div className="rounded-md border border-line bg-surface px-3 py-2">
          <p className="text-xs text-text-dim">{t("dual.seat2")}</p>
          <p className="text-xs text-text-dim">
            {t("dual.need")} {roleLabel ? t(roleLabel) : second}
          </p>
          <p className="mt-2 text-sm">{pending ? t("dual.wait") : t("dual.seat2")}</p>
        </div>
      </div>
      {mine && <p className="text-sm text-warn">{t("markets.stood")}</p>}
      {pending ? <DualPayload payload={pending.payload} /> : null}
      {pending?.reason ? <p className="text-sm text-text-dim">{pending.reason}</p> : null}
      {needReason && reason !== undefined && onReason && <ReasonBox value={reason} onChange={onReason} />}
      {showConfirm && (
        <Button
          type="button"
          disabled={(disabled && !confirmSecond) || mine || !staff?.may_approve || !canSeat}
          onClick={() => {
            onConfirm?.(pending);
            window.setTimeout(() => {
              void opsJson<{ pending?: DualPending | null }>(
                `/ops/dual?kind=${encodeURIComponent(kind)}&target=${encodeURIComponent(pending?.target ?? target)}`
              ).then((body) => setPending(body.ok ? (body.body.pending ?? null) : null));
            }, 400);
          }}
        >
          {confirmSecond ? t("kyc.confirmSecond") : (confirmLabel ?? t("dual.stand"))}
        </Button>
      )}
      {!staff?.may_approve && <p className="text-sm text-warn">{t("header.cooloff")}</p>}
    </div>
  );
}

export function ConfirmDestroy({
  expect,
  value,
  onChange,
  label,
  disabled,
  onConfirm,
}: {
  expect: string;
  value: string;
  onChange: (value: string) => void;
  label: string;
  disabled?: boolean;
  onConfirm: () => void;
}) {
  const { t } = useI18n();
  const ready = value.trim() === expect;
  return (
    <div className="space-y-2">
      <label className="block text-xs text-text-dim">
        {t("destroy.type")} {expect}
        <input className={cn(fieldClass, "mt-1")} value={value} onChange={(event) => onChange(event.target.value)} />
      </label>
      <Button
        type="button"
        variant="danger"
        disabled={disabled || !ready}
        className={ready ? "bg-danger text-[#2A0C0A] hover:bg-danger/90" : undefined}
        onClick={onConfirm}
      >
        {label}
      </Button>
    </div>
  );
}

export function Toast({ text }: { text: string | null }) {
  if (!text) return null;
  return <p className="mt-3 text-sm">{text}</p>;
}

export function MoreButton({ show, onClick }: { show: boolean; onClick: () => void }) {
  const { t } = useI18n();
  if (!show) return null;
  return (
    <div className="mt-3">
      <Button type="button" variant="neutral" onClick={onClick}>
        {t("list.more")}
      </Button>
    </div>
  );
}
