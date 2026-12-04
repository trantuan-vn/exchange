"use client";

import { useEffect, useRef, useState } from "react";
import { AuthState, ClientState, useTurnkey, type Wallet as TurnkeyWallet } from "@turnkey/react-wallet-kit";
import { useExchangeStore } from "@/lib/store";
import { getExchangeClient } from "@/lib/api";
import { openWalletSession } from "@/lib/session";
import { Button } from "@/components/ui/button";
import { Copy, CheckCircle2, LogOut, Wallet } from "lucide-react";
import { toast } from "sonner";

function ethereumAddress(wallets: TurnkeyWallet[]): string | undefined {
  const accounts = wallets.flatMap((wallet) =>
    (wallet.accounts ?? [])
      .filter((item) => item.address && item.addressFormat === "ADDRESS_FORMAT_ETHEREUM")
      .map((item) => ({ address: item.address as string, source: wallet.source }))
  );

  // A connected external wallet is the address the user just authenticated with.
  // Email and passkey sessions fall back to the embedded trading wallet.
  return (
    accounts.find((item) => item.source === "connected")?.address ??
    accounts.find((item) => item.source === "embedded")?.address
  );
}

export function AuthButton() {
  const { handleLogin, wallets, authState, clientState, logout, createWallet, createWalletAccounts, refreshWallets, httpClient } =
    useTurnkey();
  const userAddress = useExchangeStore((state) => state.userAddress);
  const accountId = useExchangeStore((state) => state.accountId);
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const setSession = useExchangeStore((state) => state.setSession);
  const clearUser = useExchangeStore((state) => state.clearUser);
  const [copied, setCopied] = useState(false);
  const [provisionError, setProvisionError] = useState<string | null>(null);
  const [provisionAttempt, setProvisionAttempt] = useState(0);
  const provisioningRef = useRef(false);

  // Embedded signups create a trading wallet with the sub-org. If that account
  // is missing after auth, create it here. External wallets already have an address.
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
          toast.success("Wallet connected successfully");
        } catch (err) {
          if (!cancelled) {
            toast.error(err instanceof Error ? err.message : "Could not open a trading session");
          }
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
          await createWalletAccounts({
            walletId: embedded.walletId,
            accounts: ["ADDRESS_FORMAT_ETHEREUM"],
          });
          return;
        }

        await createWallet({
          walletName: "Trading Wallet",
          accounts: ["ADDRESS_FORMAT_ETHEREUM"],
        });
      } catch (error) {
        provisioningRef.current = false;
        const message = error instanceof Error ? error.message : "Could not finish wallet setup";
        setProvisionError(message);
      }
    })();
  }, [
    authState,
    clientState,
    wallets,
    provisionAttempt,
    refreshWallets,
    createWallet,
    createWalletAccounts,
  ]);

  const handleLogout = () => {
    const client = getExchangeClient();
    void client.rest.closeSession().catch(() => undefined);
    client.setSessionToken(null);
    logout();
    clearUser();
    toast.success("Wallet disconnected");
  };

  const handleCopyAddress = async () => {
    if (!userAddress) return;

    try {
      await navigator.clipboard.writeText(userAddress);
      setCopied(true);
      toast.success("Address copied to clipboard!");
      setTimeout(() => setCopied(false), 2000);
    } catch {
      toast.error("Failed to copy address");
    }
  };

  if (isAuthenticated && userAddress) {
    return (
      <div className="flex items-center gap-2">
        <Button
          size="sm"
          variant="outline"
          onClick={handleCopyAddress}
          className="gap-2 transition-all duration-200 hover:scale-[1.02] hover:shadow-md hover:bg-primary/5 hover:border-primary/50 active:scale-[0.98]"
        >
          <Wallet className="h-3.5 w-3.5 text-primary/70" />
          <span className="font-mono text-xs">
            {userAddress.slice(0, 6)}...{userAddress.slice(-4)}
          </span>
          {copied ? (
            <CheckCircle2 className="h-3.5 w-3.5 text-green-500" />
          ) : (
            <Copy className="h-3.5 w-3.5 text-muted-foreground" />
          )}
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={handleLogout}
          className="gap-1.5 transition-all duration-200 hover:scale-[1.02] hover:shadow-md hover:bg-destructive/5 hover:border-destructive/50 hover:text-destructive active:scale-[0.98]"
        >
          <LogOut className="h-3.5 w-3.5" />
          Disconnect
        </Button>
      </div>
    );
  }

  if (authState === AuthState.Authenticated) {
    return (
      <Button
        size="sm"
        variant="default"
        disabled={!provisionError}
        className="gap-1.5 backdrop-blur-md bg-primary/80 hover:bg-primary/90 border-b-[3px] border-b-primary"
        onClick={() => {
          provisioningRef.current = false;
          setProvisionError(null);
          setProvisionAttempt((attempt) => attempt + 1);
        }}
      >
        <Wallet className="h-4 w-4" />
        {provisionError ? "Retry connection" : "Connecting..."}
      </Button>
    );
  }

  return (
    <Button
      size="sm"
      variant="default"
      className="gap-1.5 backdrop-blur-md bg-primary/80 hover:bg-primary/90 border-b-[3px] border-b-primary shadow-[0_3px_2px_0px_rgba(180,150,255,0.6),0_1px_1px_0px_rgba(255,255,255,0.5)] cursor-pointer transition-all duration-200 hover:scale-[1.02] hover:shadow-[0_4px_6px_0px_rgba(180,150,255,0.65),0_1px_2px_0px_rgba(255,255,255,0.6)] active:scale-[0.98]"
      onClick={() => handleLogin()}
    >
      <Wallet className="h-4 w-4" />
      Connect Wallet
    </Button>
  );
}
