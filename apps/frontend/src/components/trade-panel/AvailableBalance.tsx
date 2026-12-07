import { formatAtoms } from "@/lib/money";

export function AvailableBalance({
  side,
  availableBaseAtoms,
  availableQuoteAtoms,
  baseTicker,
  quoteTicker,
  baseDecimals,
  quoteDecimals,
  isAuthenticated,
}: {
  side: "buy" | "sell";
  availableBaseAtoms: string;
  availableQuoteAtoms: string;
  baseTicker: string;
  quoteTicker: string;
  baseDecimals: number;
  quoteDecimals: number;
  isAuthenticated: boolean;
}) {
  const atoms = side === "buy" ? availableQuoteAtoms : availableBaseAtoms;
  const decimals = side === "buy" ? quoteDecimals : baseDecimals;
  const ticker = side === "buy" ? quoteTicker : baseTicker;
  return (
    <div className="flex items-baseline justify-between text-xs">
      <span className="text-text-dim">Khả dụng</span>
      <span className="num text-[13px] text-text">
        {isAuthenticated ? formatAtoms(atoms, decimals) : "0"} <span className="text-text-dim">{ticker}</span>
      </span>
    </div>
  );
}
