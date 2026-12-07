import { Button } from "@/components/ui/button";
import type { Token } from "@/lib/types/exchange";

type OrderSide = "buy" | "sell";

interface SubmitButtonProps {
  side: OrderSide;
  baseToken: Token;
  isAuthenticated: boolean;
  loading: boolean;
  /** When set and not approved, the place button stays disabled. */
  accountStatus?: string | null;
}

export function SubmitButton({
  side,
  baseToken,
  isAuthenticated,
  loading,
  accountStatus,
}: SubmitButtonProps) {
  const notApproved = Boolean(accountStatus && accountStatus !== "approved");
  const getButtonText = () => {
    if (loading) return "Placing Order...";
    if (!isAuthenticated) return "Connect Wallet";
    if (notApproved) return `Account ${accountStatus}`;
    return `${side === "buy" ? "Buy" : "Sell"} ${baseToken.ticker}`;
  };

  return (
    <Button
      type="submit"
      disabled={loading || !isAuthenticated || notApproved}
      size="default"
      className={`w-full font-semibold text-sm h-10 transition-all ${
        side === "buy" ? "bg-green-600 hover:bg-green-700 text-white" : "bg-red-600 hover:bg-red-700 text-white"
      }`}
    >
      {getButtonText()}
    </Button>
  );
}
