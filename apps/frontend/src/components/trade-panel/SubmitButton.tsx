"use client";

import Link from "next/link";
import { useTurnkey } from "@turnkey/react-wallet-kit";
import type { PlaceAction } from "@/lib/place-action";

export function SubmitButton({
  action,
  loading,
  awaitingPreview,
  error,
  success,
}: {
  action: PlaceAction;
  loading: boolean;
  awaitingPreview: boolean;
  error: { sentence: string; code?: string } | null;
  success: string | null;
}) {
  const { handleLogin } = useTurnkey();
  const buy = action.kind === "submit" ? action.label.startsWith("Mua") : true;
  const colors =
    action.kind === "submit"
      ? buy
        ? "bg-up text-buy-ink"
        : "bg-down text-sell-ink"
      : "bg-surface-2 text-text";

  let label = action.kind === "login" ? "Đăng nhập để đặt lệnh" : action.label;
  if (loading) label = "Đang gửi";
  const disabled = action.kind === "disabled" || loading || (action.kind === "submit" && awaitingPreview);

  const button =
    action.kind === "link" ? (
      <Link href="/account" className={`flex h-10 items-center justify-center rounded-md text-sm font-medium ${colors}`}>
        {action.label}
      </Link>
    ) : (
      <button
        type={action.kind === "submit" ? "submit" : "button"}
        disabled={disabled}
        onClick={action.kind === "login" ? () => handleLogin() : undefined}
        className={`flex h-10 w-full items-center justify-center rounded-md text-sm font-medium disabled:opacity-50 ${colors}`}
      >
        <span>{error && action.kind === "submit" ? error.sentence : label}</span>
        {error?.code && action.kind === "submit" && <span className="ml-2 text-[10px] opacity-70">{error.code}</span>}
      </button>
    );

  const note = action.kind === "disabled" || action.kind === "link" ? action.note : undefined;

  return (
    <div className="space-y-2">
      {button}
      {note && <p className="text-xs text-text-dim">{note}</p>}
      {success && <p className="text-xs text-ok">{success}</p>}
    </div>
  );
}
