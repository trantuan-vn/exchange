type OrderType = "limit" | "market";

export function OrderTypeSelector({ value, onChange }: { value: OrderType; onChange: (value: OrderType) => void }) {
  return (
    <div className="grid grid-cols-2 border-b border-line">
      {(["limit", "market"] as const).map((item) => (
        <button
          key={item}
          type="button"
          onClick={() => onChange(item)}
          className={`h-9 text-sm ${value === item ? "text-text" : "text-text-dim"}`}
        >
          {item === "limit" ? "Limit" : "Market"}
        </button>
      ))}
    </div>
  );
}
