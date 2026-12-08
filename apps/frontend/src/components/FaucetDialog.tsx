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
import { useTurnkey } from "@turnkey/react-wallet-kit";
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

const testToolsEnabled = process.env.NEXT_PUBLIC_TEST_TOOLS === "1";

export function FaucetDialog({
  controlled = false,
  open: externalOpen,
  onOpenChange: externalOnOpenChange,
  trigger,
}: FaucetDialogProps) {
  const { handleLogin } = useTurnkey();
  const tokensRecord = useExchangeStore((state) => state.tokens);
  const userAddress = useExchangeStore((state) => state.userAddress);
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
      setCustody(new Set(tokens.filter((_, index) => results[index]?.status === "fulfilled").map((token) => token.ticker)));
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
    if (!userAddress || !selectedToken) {
      return;
    }
    if (custody.has(selectedToken)) {
      toast.error("Tài sản này dùng lưu ký, không cấp số thử");
      return;
    }

    setLoading(true);

    try {
      const token = tokens.find((item) => item.ticker === selectedToken);
      const decimals = token?.decimals ?? 0;
      const amount = BigInt(Math.floor(1000 * 10 ** decimals)).toString();
      const apiUrl = process.env.NEXT_PUBLIC_API_URL || "http://localhost:8888";
      const response = await fetch(`${apiUrl}/api/admin`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          type: "faucet",
          signing_address: userAddress.toLowerCase(),
          token_ticker: selectedToken,
          amount,
        }),
      });
      if (response.status === 404) {
        toast.error("Máy chủ này không cấp số thử");
        return;
      }
      if (!response.ok) {
        const body = (await response.json().catch(() => null)) as { error?: string; code?: string } | null;
        if (body?.code === "CUSTODY_ASSET") {
          const ticker = selectedToken;
          setCustody((prev) => new Set([...prev, ticker]));
          setSelectedToken("");
          toast.error("Tài sản này dùng lưu ký, không cấp số thử", {
            description: "Nạp tài sản này qua trang Ví.",
          });
          return;
        }
        throw new Error(body?.error || "Không cấp được số thử");
      }

      toast.success(`Đã nhận 1000 ${selectedToken}`);

      // Reset selection after success
      setSelectedToken("");
    } catch (err) {
      console.error("Test credit error:", err);
      toast.error("Không cấp được số thử", {
        description: err instanceof Error ? err.message : "Thử lại sau",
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
      Cấp số thử
    </Button>
  );

  if (!testToolsEnabled) return null;

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      {!controlled && <DialogTrigger asChild>{trigger ?? defaultTrigger}</DialogTrigger>}
      <DialogContent className="border-line bg-surface sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="text-xl text-text">Cấp số thử</DialogTitle>
          <DialogDescription className="text-text-dim">
            Không có trên bản vận hành.
            {isAuthenticated ? " Chọn một tài sản để nhận 1000 đơn vị thử." : " Đăng nhập trước khi nhận số thử."}
          </DialogDescription>
        </DialogHeader>

        {!isAuthenticated ? (
          <div className="flex flex-col items-center gap-4 py-6">
            <p className="text-sm text-muted-foreground text-center">
              Đăng nhập trước khi nhận số thử.
            </p>
            <Button
              onClick={() => {
                waitingForAuthRef.current = true;
                setOpen(false);
                handleLogin();
              }}
              className="bg-primary/90 hover:bg-primary border border-primary/30 shadow-lg transition-all"
            >
              Đăng nhập
            </Button>
          </div>
        ) : (
          <div className="space-y-4 py-4">
            <div className="space-y-2">
              <Label htmlFor="token-select" className="text-sm font-medium">
                Tài sản
              </Label>
              <Select value={selectedToken} onValueChange={setSelectedToken}>
                <SelectTrigger
                  id="token-select"
                  className="w-full bg-background/60 border-border/40 hover:bg-background/80 hover:border-border/60 transition-colors"
                >
                  <SelectValue placeholder="Chọn tài sản" />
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
              onClick={handleFaucet}
              disabled={!selectedToken || loading}
              className="w-full bg-linear-to-br from-primary/90 to-primary/70 hover:from-primary hover:to-primary/80 shadow-lg hover:shadow-xl border border-primary/30 transition-all gap-2"
              size="lg"
            >
              <Droplet className="h-4 w-4" />
              {loading ? "Đang cấp" : "Nhận 1000"}
            </Button>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
