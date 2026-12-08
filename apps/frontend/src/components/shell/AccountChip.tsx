"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { AuthState, ClientState, useTurnkey, type Wallet as TurnkeyWallet } from "@turnkey/react-wallet-kit";
import { ChevronDown, LogOut, User, Wallet } from "lucide-react";
import { useExchangeStore } from "@/lib/store";
import { getExchangeClient } from "@/lib/api";
import { openWalletSession } from "@/lib/session";
import { shortenAddress } from "@/lib/money";
import { useT } from "@/lib/i18n";
import { FaucetDialog } from "@/components/FaucetDialog";
import { toast } from "sonner";
import { cn } from "@/lib/utils";

const testToolsEnabled = process.env.NEXT_PUBLIC_TEST_TOOLS === "1";

function ethereumAddress(wallets: TurnkeyWallet[]): string | undefined {
  const accounts = wallets.flatMap((wallet) =>
    (wallet.accounts ?? [])
      .filter((item) => item.address && item.addressFormat === "ADDRESS_FORMAT_ETHEREUM")
      .map((item) => ({ address: item.address as string, source: wallet.source }))
  );
  return (
    accounts.find((item) => item.source === "connected")?.address ??
    accounts.find((item) => item.source === "embedded")?.address
  );
}

export function AccountChip() {
  const t = useT();
  const { handleLogin, wallets, authState, clientState, logout, createWallet, createWalletAccounts, refreshWallets, httpClient } =
    useTurnkey();
  const userAddress = useExchangeStore((state) => state.userAddress);
  const accountId = useExchangeStore((state) => state.accountId);
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const accountStatus = useExchangeStore((state) => state.accountStatus);
  const displayName = useExchangeStore((state) => state.displayName);
  const kycGate = useExchangeStore((state) => state.kycGate);
  const setSession = useExchangeStore((state) => state.setSession);
  const clearUser = useExchangeStore((state) => state.clearUser);
  const [open, setOpen] = useState(false);
  const [provisionError, setProvisionError] = useState<string | null>(null);
  const [provisionAttempt, setProvisionAttempt] = useState(0);
  const provisioningRef = useRef(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (authState === AuthState.Authenticated) {
      const address = ethereumAddress(wallets);
      if (!address || !httpClient || (address === userAddress && accountId)) return;
      let cancelled = false;
      void (async () => {
        try {
          const session = await openWalletSession(httpClient, address);
          if (cancelled) return;
          setSession(address, session.account_id);
          toast.success("Đã đăng nhập");
        } catch (err) {
          if (!cancelled) toast.error(err instanceof Error ? err.message : "Không mở được phiên");
        }
      })();
      return () => {
        cancelled = true;
      };
    }
    if (authState === AuthState.Unauthenticated && isAuthenticated) {
      getExchangeClient().setSessionToken(null);
      clearUser();
    }
  }, [authState, wallets, userAddress, accountId, isAuthenticated, httpClient, setSession, clearUser]);

  useEffect(() => {
    if (authState !== AuthState.Authenticated || clientState !== ClientState.Ready) {
      provisioningRef.current = false;
      return;
    }
    if (ethereumAddress(wallets) || provisioningRef.current) return;
    provisioningRef.current = true;
    setProvisionError(null);
    void (async () => {
      try {
        const latest = (await refreshWallets()) ?? [];
        if (ethereumAddress(latest)) return;
        const embedded = latest.find((wallet) => wallet.source === "embedded");
        if (embedded) {
          await createWalletAccounts({ walletId: embedded.walletId, accounts: ["ADDRESS_FORMAT_ETHEREUM"] });
          return;
        }
        await createWallet({ walletName: "Trading Wallet", accounts: ["ADDRESS_FORMAT_ETHEREUM"] });
      } catch (error) {
        provisioningRef.current = false;
        setProvisionError(error instanceof Error ? error.message : "Không tạo được ví");
      }
    })();
  }, [authState, clientState, wallets, provisionAttempt, refreshWallets, createWallet, createWalletAccounts]);

  useEffect(() => {
    if (!open) return;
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
  }, [open]);

  const signOut = () => {
    const client = getExchangeClient();
    void client.rest.closeSession().catch(() => undefined);
    client.setSessionToken(null);
    logout();
    clearUser();
    setOpen(false);
    toast.success("Đã thoát");
  };

  if (!isAuthenticated || !userAddress) {
    if (authState === AuthState.Authenticated) {
      return (
        <button
          type="button"
          className="inline-flex h-8 items-center gap-1.5 rounded-md bg-surface-2 px-3 text-sm text-text"
          disabled={!provisionError}
          onClick={() => {
            provisioningRef.current = false;
            setProvisionError(null);
            setProvisionAttempt((attempt) => attempt + 1);
          }}
        >
          {provisionError ? t("auth.retry") : t("auth.entering")}
        </button>
      );
    }
    return (
      <button
        type="button"
        className="inline-flex h-8 items-center gap-1.5 rounded-md bg-brand px-3 text-sm font-medium text-primary-foreground"
        onClick={() => handleLogin()}
      >
        <User className="h-3.5 w-3.5" />
        {t("auth.login")}
      </button>
    );
  }

  if (kycGate === "loading") {
    return <span className="px-3 text-sm text-text-dim">Đang đọc hồ sơ</span>;
  }

  const label = displayName || shortenAddress(userAddress);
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
        ? "Đang xét duyệt"
        : accountStatus === "restricted"
          ? "Bị hạn chế"
          : accountStatus === "suspended"
            ? "Bị tạm ngưng"
            : accountStatus === "closed"
              ? "Đã đóng"
              : "Hồ sơ";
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
          <Link
            href="/wallet"
            className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2"
            onClick={() => setOpen(false)}
          >
            <Wallet className="h-3.5 w-3.5 text-text-dim" />
            {t("auth.wallet")}
          </Link>
          <Link
            href="/account"
            className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2"
            onClick={() => setOpen(false)}
          >
            <User className="h-3.5 w-3.5 text-text-dim" />
            {t("auth.profile")}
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
              <FaucetDialog />
              <p className="mt-1 text-xs text-text-dim">Không có trên bản vận hành</p>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
