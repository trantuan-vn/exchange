"use client";

import { useMemo } from "react";
import { ColumnDef } from "@tanstack/react-table";
import { useExchangeStore, selectSelectedMarket } from "@/lib/store";
import { useUserTrades } from "@/lib/hooks";
import type { Trade } from "@/lib/types/exchange";
import { DataTable } from "@/components/ui/data-table";

type Row = Trade & { side: "buy" | "sell" };

export function RecentTrades() {
  const selectedMarket = useExchangeStore(selectSelectedMarket);
  const accountId = useExchangeStore((state) => state.accountId);
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const userTrades = useUserTrades();
  const trades: Row[] = useMemo(
    () => userTrades.map((trade) => ({ ...trade, side: trade.buyer_account_id === accountId ? "buy" : "sell" })),
    [userTrades, accountId]
  );

  const columns = useMemo<ColumnDef<Row>[]>(
    () => [
      {
        accessorKey: "timestamp",
        header: "Giờ",
        cell: ({ row }) => (
          <span className="text-xs text-text-dim">
            {(row.getValue("timestamp") as Date).toLocaleTimeString("vi-VN")}
          </span>
        ),
      },
      { accessorKey: "market_id", header: "Cặp" },
      {
        accessorKey: "side",
        header: "Chiều",
        cell: ({ row }) => {
          const buy = row.getValue("side") === "buy";
          return <span className={buy ? "text-up" : "text-down"}>{buy ? "Mua" : "Bán"}</span>;
        },
      },
      {
        accessorKey: "priceDisplay",
        header: () => <div className="text-right">Giá</div>,
        cell: ({ row }) => <div className="num text-[13px]">{row.getValue("priceDisplay")}</div>,
      },
      {
        accessorKey: "sizeDisplay",
        header: () => <div className="text-right">Khối lượng</div>,
        cell: ({ row }) => <div className="num text-[13px]">{row.getValue("sizeDisplay")}</div>,
      },
    ],
    []
  );

  if (!selectedMarket) return <p className="p-4 text-sm text-text-dim">Chọn một cặp để xem khớp.</p>;
  if (!isAuthenticated) return <p className="p-4 text-sm text-text-dim">Đăng nhập để xem khớp của bạn.</p>;
  if (trades.length === 0) return <p className="p-4 text-sm text-text">Chưa có khớp của bạn.</p>;

  return (
    <div className="h-full">
      <DataTable columns={columns} data={trades} emptyMessage="Chưa có khớp của bạn" />
    </div>
  );
}
