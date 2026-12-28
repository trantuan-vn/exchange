"use client";

import { cn } from "@/lib/utils";
import { statusKey, statusTone } from "@/lib/labels";
import { useI18n, type Key } from "@/lib/i18n";

export function Button({
  variant = "neutral",
  className,
  ...props
}: React.ComponentProps<"button"> & { variant?: "neutral" | "brand" | "danger" | "ghost" }) {
  return (
    <button
      className={cn(
        "inline-flex h-8 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-3 text-sm transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-50",
        variant === "neutral" && "border border-line bg-surface-2 text-text hover:bg-canvas",
        variant === "brand" && "bg-brand font-medium text-[#0e1110] hover:bg-brand/90",
        variant === "danger" && "border border-danger bg-transparent text-danger hover:bg-danger/10",
        variant === "ghost" && "text-text-dim hover:bg-surface-2 hover:text-text",
        className
      )}
      {...props}
    />
  );
}

export function Badge({
  tone = "neutral",
  className,
  children,
}: {
  tone?: "ok" | "warn" | "danger" | "neutral" | "brand";
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 whitespace-nowrap rounded-md px-1.5 py-0.5 text-xs",
        tone === "ok" && "bg-ok/12 text-ok",
        tone === "warn" && "bg-warn/12 text-warn",
        tone === "danger" && "bg-danger/12 text-danger",
        tone === "brand" && "bg-brand/15 text-brand",
        tone === "neutral" && "bg-surface-2 text-text-dim",
        className
      )}
    >
      {children}
    </span>
  );
}

export function StatusBadge({
  code,
  empty,
  hideCode = false,
}: {
  code: string | null | undefined;
  empty: Key;
  hideCode?: boolean;
}) {
  const { t } = useI18n();
  const key = statusKey(code);
  return (
    <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
      <Badge tone={statusTone(code)}>{key ? t(key) : code || t(empty)}</Badge>
      {!hideCode && key && code && <span className="num text-[11px] text-text-dim">{code}</span>}
    </span>
  );
}

export function PageHeader({ title, hint }: { title: string; hint?: string }) {
  return (
    <header className="mb-4">
      <h1 className="text-xl font-medium tracking-tight">{title}</h1>
      {hint && <p className="mt-1 max-w-2xl text-sm text-text-dim">{hint}</p>}
    </header>
  );
}

export function Panel({ className, children }: { className?: string; children: React.ReactNode }) {
  return (
    <section className={cn("overflow-x-auto rounded-lg border border-line bg-surface", className)}>{children}</section>
  );
}

export function EmptyRow({ colSpan, children }: { colSpan: number; children: React.ReactNode }) {
  return (
    <tr>
      <td colSpan={colSpan} className="px-3 py-8 text-center text-sm text-text-dim">
        {children}
      </td>
    </tr>
  );
}

export const th = "h-9 whitespace-nowrap px-3 text-left text-xs font-normal text-text-dim";
export const td = "h-9 whitespace-nowrap px-3 align-middle";
export const thEnd = `${th} sticky right-0 bg-surface text-right`;
export const tdEnd = `${td} sticky right-0 bg-surface text-right`;

export function Note({
  tone = "neutral",
  children,
}: {
  tone?: "neutral" | "warn" | "danger" | "ok";
  children: React.ReactNode;
}) {
  return (
    <p
      className={cn(
        "rounded-md border px-3 py-2 text-sm",
        tone === "neutral" && "border-line bg-surface text-text",
        tone === "warn" && "border-warn/30 bg-warn/10 text-warn",
        tone === "danger" && "border-danger/30 bg-danger/10 text-danger",
        tone === "ok" && "border-ok/30 bg-ok/10 text-ok"
      )}
    >
      {children}
    </p>
  );
}

export const fieldClass =
  "h-9 w-full rounded-md border border-line bg-surface-2 px-3 text-sm text-text outline-none placeholder:text-text-dim";
