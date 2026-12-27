"use client";

import { useEffect, useState } from "react";
import { ReasonBox } from "@/components/Shell";
import { Button, fieldClass } from "@/components/ui";
import { loadPeers, loadStaff, type StaffPeer } from "@/lib/ops";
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
  actorB,
  onActorB,
  reason,
  onReason,
  needReason = false,
  disabled = false,
  confirmLabel,
  onConfirm,
  showConfirm = true,
}: {
  role: string;
  peerRole?: string;
  actorB: string;
  onActorB: (value: string) => void;
  reason?: string;
  onReason?: (value: string) => void;
  needReason?: boolean;
  disabled?: boolean;
  confirmLabel?: string;
  onConfirm?: () => void;
  showConfirm?: boolean;
}) {
  const { t } = useI18n();
  const staff = loadStaff();
  const [peers, setPeers] = useState<StaffPeer[]>([]);
  const second = peerRole ?? role;
  useEffect(() => {
    void loadPeers(second).then(setPeers);
  }, [second]);
  const roleLabel = roleKey(second);
  return (
    <div className="space-y-3 rounded-md border border-line bg-canvas p-3">
      <p className="text-sm font-medium">{t("dual.title")}</p>
      <div className="grid gap-2 text-sm sm:grid-cols-2">
        <div className="rounded-md border border-line bg-surface px-3 py-2">
          <p className="text-xs text-text-dim">{t("dual.seat1")}</p>
          <p>{staff?.display_name}</p>
          <p className="text-xs text-text-dim">{t("dual.locked")}</p>
        </div>
        <div className="rounded-md border border-line bg-surface px-3 py-2">
          <p className="text-xs text-text-dim">{t("dual.seat2")}</p>
          <p className="text-xs text-text-dim">
            {t("dual.need")} {roleLabel ? t(roleLabel) : role}
          </p>
          <select className={cn(fieldClass, "mt-2")} value={actorB} onChange={(event) => onActorB(event.target.value)}>
            <option value="">{t("dual.pick")}</option>
            {peers.map((peer) => (
              <option key={peer.id} value={peer.id}>
                {peer.display_name}
              </option>
            ))}
          </select>
        </div>
      </div>
      {needReason && reason !== undefined && onReason && <ReasonBox value={reason} onChange={onReason} />}
      {showConfirm && (
        <Button type="button" disabled={disabled || !actorB || !staff?.may_approve} onClick={onConfirm}>
          {confirmLabel ?? t("kyc.confirmSecond")}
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
