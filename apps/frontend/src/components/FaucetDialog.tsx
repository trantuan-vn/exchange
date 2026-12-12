"use client";

import { useState, useEffect, useRef, useMemo } from "react";
import { useExchangeStore } from "@/lib/store";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Label } from "@/components/ui/label";
import { toast } from "sonner";
import { loginWithPasskey } from "@/lib/session";
import { dripTestFunds, testToolsEnabled } from "@/lib/faucet";
import { useT, useTf } from "@/lib/i18n";
import { Droplet } from "lucide-react";

interface FaucetDialogProps {
  /** If true, dialog is controlled externally via open/onOpenChange */
  controlled?: boolean;
  /** External open state (only used when controlled=true) */
  open?: boolean;
  /** External open change handler (only used when controlled=true) */
  onOpenChange?: (open: boolean) => void;
  /** Custom trigger element (only used when controlled=false) */
  trigger?: React.ReactNode;
}

export function FaucetDialog({
  controlled = false,
  open: externalOpen,
  onOpenChange: externalOnOpenChange,
  trigger,
}: FaucetDialogProps) {
  const t = useT();
  const tf = useTf();
  const tokensRecord = useExchangeStore((state) => state.tokens);
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);

  // Convert Record to array with useMemo to avoid recreating on every render
  const tokens = useMemo(() => Object.values(tokensRecord), [tokensRecord]);
  const client = useExchangeClient();
  const [internalOpen, setInternalOpen] = useState(false);
  const [selectedToken, setSelectedToken] = useState<string>("");
  const [loading, setLoading] = useState(false);
  const [custody, setCustody] = useState<ReadonlySet<string>>(new Set());
  const waitingForAuthRef = useRef(false);

  // Use controlled or internal state
  const open = controlled ? (externalOpen ?? false) : internalOpen;
  const setOpen = useMemo(
    () => (controlled ? (externalOnOpenChange ?? (() => {})) : setInternalOpen),
    [controlled, externalOnOpenChange, setInternalOpen]
  );

  // Custody assets are funded by deposits only; the server refuses them with CUSTODY_ASSET.
  useEffect(() => {
    if (!open || !testToolsEnabled) return;
    let cancelled = false;
    void Promise.allSettled(tokens.map((token) => client.rest.getTransferPolicy(token.ticker))).then((results) => {
      if (cancelled) return;
      setCustody(
        new Set(tokens.filter((_, index) => results[index]?.status === "fulfilled").map((token) => token.ticker))
      );
    });
    return () => {
      cancelled = true;
    };
  }, [open, tokens, client]);

  const faucetTokens = tokens.filter((token) => !custody.has(token.ticker));

  // Reopen faucet after successful wallet connection
  useEffect(() => {
    if (isAuthenticated && waitingForAuthRef.current) {
      waitingForAuthRef.current = false;
      setOpen(true);
    }
  }, [isAuthenticated, setOpen]);

  const handleFaucet = async () => {
    if (!selectedToken) {
      return;
    }
    if (custody.has(selectedToken)) {
      toast.error(t("faucet.custody"));
      return;
    }

    setLoading(true);

    try {
      const token = tokens.find((item) => item.ticker === selectedToken);
      const decimals = token?.decimals ?? 0;
      await dripTestFunds(selectedToken, decimals);
      toast.success(tf("faucet.success", { token: selectedToken }));
      setSelectedToken("");
      setOpen(false);
    } catch (err) {
      const tagged = err as Error & { code?: string };
      if (tagged.code === "UNAVAILABLE") {
        toast.error(t("faucet.unavailable"));
        return;
      }
      if (tagged.code === "CUSTODY_ASSET") {
        const ticker = selectedToken;
        setCustody((prev) => new Set([...prev, ticker]));
        setSelectedToken("");
        toast.error(t("faucet.custody"), {
          description: t("faucet.custodyHint"),
        });
        return;
      }
      toast.error(t("faucet.failed"), {
        description: tagged.message && tagged.message !== "FAILED" ? tagged.message : t("faucet.retry"),
      });
    } finally {
      setLoading(false);
    }
  };

  // Default trigger button
  const defaultTrigger = (
    <Button
      size="sm"
      variant="outline"
      className="gap-2 transition-all duration-200 hover:scale-[1.02] hover:shadow-md hover:bg-primary/5 hover:border-primary/50 active:scale-[0.98]"
    >
      <Droplet className="h-4 w-4" />
      {t("faucet.title")}
    </Button>
  );

  if (!testToolsEnabled) return null;

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      {!controlled && <DialogTrigger asChild>{trigger ?? defaultTrigger}</DialogTrigger>}
      <DialogContent className="border-line bg-surface sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="text-xl text-text">{t("faucet.title")}</DialogTitle>
          <DialogDescription className="text-text-dim">
            {t("faucet.notProduction")}
            {isAuthenticated ? ` ${t("faucet.lead")}` : ` ${t("faucet.needLogin")}`}
          </DialogDescription>
        </DialogHeader>

        {!isAuthenticated ? (
          <div className="flex flex-col items-center gap-4 py-6">
            <p className="text-sm text-muted-foreground text-center">{t("faucet.needLogin")}</p>
            <Button
              onClick={() => {
                waitingForAuthRef.current = true;
                setOpen(false);
                void loginWithPasskey();
              }}
              className="bg-primary/90 hover:bg-primary border border-primary/30 shadow-lg transition-all"
            >
              {t("auth.login")}
            </Button>
          </div>
        ) : (
          <div className="space-y-4 py-4">
            <div className="space-y-2">
              <Label htmlFor="token-select" className="text-sm font-medium">
                {t("faucet.asset")}
              </Label>
              <Select value={selectedToken} onValueChange={setSelectedToken}>
                <SelectTrigger
                  id="token-select"
                  className="w-full bg-background/60 border-border/40 hover:bg-background/80 hover:border-border/60 transition-colors"
                >
                  <SelectValue placeholder={t("faucet.pick")} />
                </SelectTrigger>
                <SelectContent className="bg-muted/95 backdrop-blur-xl border-border/50">
                  {faucetTokens.map((token) => (
                    <SelectItem key={token.ticker} value={token.ticker} className="hover:bg-accent/50">
                      <div className="flex items-center gap-2">
                        <span className="font-semibold">{token.ticker}</span>
                        <span className="text-muted-foreground text-xs">- {token.name}</span>
                      </div>
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>

            <Button
              type="button"
              onClick={() => void handleFaucet()}
              disabled={!selectedToken || loading}
              className="w-full bg-linear-to-br from-primary/90 to-primary/70 hover:from-primary hover:to-primary/80 shadow-lg hover:shadow-xl border border-primary/30 transition-all gap-2"
              size="lg"
            >
              <Droplet className="h-4 w-4" />
              {loading ? t("faucet.granting") : t("faucet.grant")}
            </Button>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
