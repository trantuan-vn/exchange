import { formatAtoms } from "@/lib/money";
import type { Token } from "@/lib/types/exchange";
import type { EstimateState } from "./hooks/useOrderEstimate";

export function OrderSummary({
  state,
  side,
  quoteToken,
  baseToken,
}: {
  state: EstimateState;
  side: "buy" | "sell";
  quoteToken: Token;
  baseToken: Token;
}) {
  if (state.status === "idle") return null;
  if (state.status === "pending") {
    return <p className="text-xs text-text-dim">Đang tính</p>;
  }
  if (state.status === "error" || !state.estimate) {
    return <p className="text-xs text-text-dim">Chưa tính được phí.</p>;
  }

  const estimate = state.estimate;
  const feeToken = estimate.feeToken === baseToken.ticker ? baseToken : quoteToken;

  return (
    <div className="space-y-1 text-xs">
      <Row label="Tổng" amount={formatAtoms(estimate.quoteAmount, quoteToken.decimals)} unit={quoteToken.ticker} />
      <Row label="Phí" amount={formatAtoms(estimate.feeAmount, feeToken.decimals)} unit={feeToken.ticker} />
      {estimate.vatAmount !== "0" && (
        <Row label="VAT" amount={formatAtoms(estimate.vatAmount, quoteToken.decimals)} unit={quoteToken.ticker} />
      )}
      {side === "sell" && (
        <>
          <Row label="Thuế" amount={formatAtoms(estimate.taxAmount, quoteToken.decimals)} unit={quoteToken.ticker} />
          {estimate.taxTreatment === "withholding" && <p className="text-text-dim">Thuế khấu trừ 0,1%</p>}
          {estimate.taxTreatment === "cost_basis" && (
            <p className="text-text-dim">Không khấu trừ tại lệnh. Giá vốn được ghi để quyết toán.</p>
          )}
          {estimate.netQuote && (
            <Row label="Nhận" amount={formatAtoms(estimate.netQuote, quoteToken.decimals)} unit={quoteToken.ticker} />
          )}
        </>
      )}
    </div>
  );
}

function Row({ label, amount, unit }: { label: string; amount: string; unit: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <span className="text-text-dim">{label}</span>
      <span className="num text-[13px] text-text">
        {amount} <span className="text-text-dim">{unit}</span>
      </span>
    </div>
  );
}
