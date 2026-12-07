import { formatNumber, toDisplayValue } from "@exchange/sdk";
import type { Token } from "@/lib/types/exchange";
import type { OrderEstimate } from "./hooks/useOrderEstimate";

type OrderSide = "buy" | "sell";

interface OrderSummaryProps {
  estimate: OrderEstimate | null;
  side: OrderSide;
  quoteToken: Token;
  baseToken: Token;
  priceDecimals: number;
}

function displayAtoms(atoms: string, decimals: number, maxDecimals: number): string {
  return formatNumber(toDisplayValue(atoms, decimals), Math.min(decimals, maxDecimals));
}

export function OrderSummary({ estimate, side, quoteToken, baseToken, priceDecimals }: OrderSummaryProps) {
  if (!estimate) {
    return null;
  }

  const displayDecimals = Math.min(priceDecimals, 4);
  const feeToken = estimate.feeToken === baseToken.ticker ? baseToken : quoteToken;
  const feeDecimals = feeToken.decimals;
  const taxNonZero = estimate.taxAmount !== "0";
  const showCostBasis = estimate.taxTreatment === "cost_basis" && side === "sell";

  return (
    <div className="relative bg-card border-x border-b border-border/60 rounded-none p-2 pt-3 font-mono text-[10px] leading-tight">
      <svg
        className="absolute top-0 left-0 w-full h-[10px] overflow-hidden"
        preserveAspectRatio="none"
        viewBox="0 0 100 10"
        xmlns="http://www.w3.org/2000/svg"
      >
        <path
          className="wave-path"
          d="M-12,5 Q-10.5,0 -9,5 T-6,5 T-3,5 T0,5 T3,5 T6,5 T9,5 T12,5 T15,5 T18,5 T21,5 T24,5 T27,5 T30,5 T33,5 T36,5 T39,5 T42,5 T45,5 T48,5 T51,5 T54,5 T57,5 T60,5 T63,5 T66,5 T69,5 T72,5 T75,5 T78,5 T81,5 T84,5 T87,5 T90,5 T93,5 T96,5 T99,5 T102,5 T105,5 T108,5 T111,5 T114,5"
          fill="none"
          stroke="hsl(var(--border))"
          strokeWidth="1.5"
          opacity="0.8"
        />
      </svg>

      <div className="text-center text-[8px] uppercase tracking-widest text-muted-foreground/60 mb-1.5 mt-1 font-medium">
        Estimate
      </div>

      <div className="border-t border-dashed border-border/50 mb-1.5"></div>

      <div className="space-y-1">
        <div className="flex justify-between items-center">
          <span className="text-muted-foreground/70 uppercase text-[9px] tracking-wide">Quote</span>
          <span className="font-medium tabular-nums text-foreground">
            {displayAtoms(estimate.quoteAmount, quoteToken.decimals, displayDecimals)} {quoteToken.ticker}
          </span>
        </div>

        <div className="flex justify-between items-center">
          <span className="text-muted-foreground/70 uppercase text-[9px] tracking-wide">Fee</span>
          <span className="font-medium tabular-nums text-foreground">
            {displayAtoms(estimate.feeAmount, feeDecimals, displayDecimals)} {feeToken.ticker}
          </span>
        </div>

        {taxNonZero && (
          <div className="flex justify-between items-center">
            <span className="text-muted-foreground/70 uppercase text-[9px] tracking-wide">Tax</span>
            <span className="font-medium tabular-nums text-foreground">
              {displayAtoms(estimate.taxAmount, quoteToken.decimals, displayDecimals)} {quoteToken.ticker}
            </span>
          </div>
        )}

        {showCostBasis && (
          <div className="flex justify-between items-center">
            <span className="text-muted-foreground/70 uppercase text-[9px] tracking-wide">Cost basis</span>
            <span className="font-medium tabular-nums text-foreground">Tracked at fill</span>
          </div>
        )}
      </div>

      <div className="border-t border-dashed border-border/50 my-1.5"></div>

      <div className="flex justify-between items-center">
        <span className="font-bold uppercase text-[9px] tracking-wider">{side === "buy" ? "You Pay" : "You Get"}</span>
        <span className="font-bold text-[11px] tabular-nums">
          {side === "sell" && estimate.netQuote
            ? `${displayAtoms(estimate.netQuote, quoteToken.decimals, displayDecimals)} ${quoteToken.ticker}`
            : `${displayAtoms(estimate.quoteAmount, quoteToken.decimals, displayDecimals)} ${quoteToken.ticker}`}
        </span>
      </div>
    </div>
  );
}
