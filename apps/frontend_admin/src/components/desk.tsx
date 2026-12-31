"use client";

import { useEffect, useState } from "react";
import { ReasonBox } from "@/components/Shell";
import { Button, fieldClass } from "@/components/ui";
import { hasRole, loadStaff, opsJson, type DualPending } from "@/lib/ops";
import { roleKey } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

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
