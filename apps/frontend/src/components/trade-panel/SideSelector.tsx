type OrderSide = "buy" | "sell";

export function SideSelector({ value, onChange }: { value: OrderSide; onChange: (value: OrderSide) => void }) {
  return (
    <div className="grid grid-cols-2 gap-2">
      <button
        type="button"
        onClick={() => onChange("buy")}
        className={`h-9 rounded-md text-sm font-medium ${value === "buy" ? "bg-up text-buy-ink" : "bg-surface-2 text-text"}`}
      >
        Mua
      </button>
      <button
        type="button"
        onClick={() => onChange("sell")}
        className={`h-9 rounded-md text-sm font-medium ${value === "sell" ? "bg-down text-sell-ink" : "bg-surface-2 text-text"}`}
      >
        Bán
      </button>
    </div>
  );
}
