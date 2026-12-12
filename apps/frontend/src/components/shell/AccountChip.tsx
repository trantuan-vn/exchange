"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { BarChart3, ChevronDown, LogOut, SlidersHorizontal, User } from "lucide-react";
import { useExchangeStore } from "@/lib/store";
import { endSession, loginWithPasskey, registerPasskey } from "@/lib/session";
import { shortenAddress } from "@/lib/money";
import { useT } from "@/lib/i18n";
import { FaucetDialog } from "@/components/FaucetDialog";
import { toast } from "sonner";
import { cn } from "@/lib/utils";

const testToolsEnabled = process.env.NEXT_PUBLIC_TEST_TOOLS === "1";

function chipLabel(displayName: string | null, userAddress: string, accountLabel: string): string {
  if (displayName) return displayName;
  if (userAddress.startsWith("passkey:")) return accountLabel;
  return shortenAddress(userAddress);
}

export function AccountChip() {
  const t = useT();
  const userAddress = useExchangeStore((state) => state.userAddress);
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const accountStatus = useExchangeStore((state) => state.accountStatus);
  const displayName = useExchangeStore((state) => state.displayName);
  const kycGate = useExchangeStore((state) => state.kycGate);
  const [open, setOpen] = useState(false);
  const [faucetOpen, setFaucetOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const pathname = usePathname();

  useEffect(() => {
    setOpen(false);
  }, [pathname]);

  useEffect(() => {
    if (!open || faucetOpen) return;
    const onPointer = (event: MouseEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onPointer);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onPointer);
      window.removeEventListener("keydown", onKey);
    };
  }, [open, faucetOpen]);

  const signOut = () => {
    setOpen(false);
    void endSession().finally(() => toast.success(t("auth.signedOut")));
  };

  const start = (mode: "login" | "register") => {
    setOpen(false);
    setBusy(true);
    const run = mode === "login" ? loginWithPasskey : registerPasskey;
    void run().finally(() => setBusy(false));
  };

  if (!isAuthenticated || !userAddress) {
    return (
      <div className="relative" ref={menuRef}>
        <button
          type="button"
          className="inline-flex h-8 items-center gap-1.5 rounded-md bg-brand px-3 text-sm font-medium text-primary-foreground disabled:opacity-60"
          disabled={busy}
          aria-expanded={open}
          onClick={() => setOpen((value) => !value)}
        >
          <User className="h-3.5 w-3.5" />
          {busy ? t("auth.entering") : t("auth.login")}
        </button>
        {open && (
          <div className="absolute right-0 z-50 mt-1 w-52 rounded-lg border border-line bg-surface py-1 text-sm">
            <button
              type="button"
              className="flex w-full px-3 py-2 text-left text-text hover:bg-surface-2"
              onClick={() => start("login")}
            >
              {t("auth.passkeyLogin")}
            </button>
            <button
              type="button"
              className="flex w-full px-3 py-2 text-left text-text hover:bg-surface-2"
              onClick={() => start("register")}
            >
              {t("auth.passkeyRegister")}
            </button>
          </div>
        )}
      </div>
    );
  }

  if (kycGate === "loading") {
    return <span className="px-3 text-sm text-text-dim">{t("auth.readingProfile")}</span>;
  }

  const label = chipLabel(displayName, userAddress, t("auth.account"));
  const menu = kycGate === "disabled" || accountStatus === "approved";

  if (!menu) {
    if (accountStatus === "draft") {
      return (
        <button
          type="button"
          className="inline-flex h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-3 text-sm text-text"
          onClick={signOut}
        >
          <LogOut className="h-3.5 w-3.5" />
          {t("auth.disconnect")}
        </button>
      );
    }
    const text =
      accountStatus === "in_review"
        ? t("auth.inReview")
        : accountStatus === "restricted"
          ? t("auth.restricted")
          : accountStatus === "suspended"
            ? t("auth.suspended")
            : accountStatus === "closed"
              ? t("auth.closed")
              : t("auth.profilePending");
    return (
      <div className="flex items-center gap-2">
        <Link
          href="/account"
          className={cn(
            "inline-flex h-8 items-center gap-1.5 rounded-md px-3 text-sm",
            accountStatus === "restricted" ? "bg-warn/15 text-warn" : "bg-surface-2 text-text"
          )}
        >
          <User className="h-3.5 w-3.5" />
          {text}
        </Link>
        <button
          type="button"
          className="inline-flex h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-3 text-sm text-text"
          onClick={signOut}
        >
          <LogOut className="h-3.5 w-3.5" />
          {t("auth.disconnect")}
        </button>
      </div>
    );
  }

  return (
    <div className="relative" ref={menuRef}>
      <button
        type="button"
        className="inline-flex h-8 max-w-[180px] items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-sm text-text"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
      >
        <span className="flex h-5 w-5 items-center justify-center rounded-full bg-brand/20 text-brand">
          <User className="h-3 w-3" />
        </span>
        <span className="truncate">{label}</span>
        <ChevronDown className="h-3.5 w-3.5 shrink-0 text-text-dim" />
      </button>
      {open && (
        <div className="absolute right-0 z-50 mt-1 w-48 rounded-lg border border-line bg-surface py-1 text-sm">
          <Link href="/account" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
            <User className="h-3.5 w-3.5 text-text-dim" />
            {t("nav.account")}
          </Link>
          <Link href="/parameters" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
            <SlidersHorizontal className="h-3.5 w-3.5 text-text-dim" />
            {t("nav.parameters")}
          </Link>
          <Link href="/stats" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
            <BarChart3 className="h-3.5 w-3.5 text-text-dim" />
            {t("nav.stats")}
          </Link>
          <button
            type="button"
            className="flex w-full items-center gap-2 px-3 py-2 text-left text-text hover:bg-surface-2"
            onClick={signOut}
          >
            <LogOut className="h-3.5 w-3.5 text-text-dim" />
            {t("auth.logout")}
          </button>
          {testToolsEnabled && (
            <div className="border-t border-line px-3 py-2">
              <button
                type="button"
                className="flex w-full items-center gap-2 rounded-md px-0 py-1 text-left text-text hover:text-text"
                onClick={() => {
                  setOpen(false);
                  setFaucetOpen(true);
                }}
              >
                {t("faucet.title")}
              </button>
              <p className="mt-1 text-xs text-text-dim">{t("faucet.notProduction")}</p>
            </div>
          )}
        </div>
      )}
      {testToolsEnabled && <FaucetDialog controlled open={faucetOpen} onOpenChange={setFaucetOpen} />}
    </div>
  );
}
