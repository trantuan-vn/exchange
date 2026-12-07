"use client";

interface OrderbookRowProps {
  price: string;
  priceValue: number;
  size: string;
  cumulative: number;
  maxCumulative: number;
  type: "bid" | "ask";
  onClick: (price: number) => void;
}

export function OrderbookRow({ price, priceValue, size, cumulative, maxCumulative, type, onClick }: OrderbookRowProps) {
  const depthPercentage = (cumulative / maxCumulative) * 100;
  const isBid = type === "bid";
  const colorClass = isBid ? "text-up" : "text-down";
  const bgClass = isBid ? "bg-up/10" : "bg-down/10";

  return (
    <div
      onClick={() => onClick(priceValue)}
      className="relative grid h-[22px] cursor-pointer grid-cols-2 items-center px-3 font-mono text-[12px] tabular-nums hover:bg-surface-2"
    >
      <div className={`absolute top-0 bottom-0 left-0 ${bgClass}`} style={{ width: `${depthPercentage}%` }} />
      <span className={`num relative z-10 text-[13px] ${colorClass}`}>{price}</span>
      <span className="num relative z-10 text-[13px] text-text">{size}</span>
    </div>
  );
}
