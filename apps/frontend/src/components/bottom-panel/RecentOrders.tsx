"use client";

import { useEffect, useMemo, useState } from "react";
import { ColumnDef } from "@tanstack/react-table";
import Link from "next/link";
import { useExchangeStore } from "@/lib/store";
import { useUserOrders, useCancelOrder } from "@/lib/hooks";
import type { Order } from "@/lib/types/exchange";
import { DataTable } from "@/components/ui/data-table";

const OPEN = new Set(["pending", "partially_filled"]);

export function RecentOrders({ mode }: { mode: "open" | "history" }) {
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const orders = useUserOrders();
  const { cancelOrder, cancelAllOrders, cancellingOrders, cancellingAll } = useCancelOrder();
  const [confirm, setConfirm] = useState(false);

  useEffect(() => {
    if (!confirm) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setConfirm(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [confirm]);
  const rows = orders.filter((order) => (mode === "open" ? OPEN.has(order.status) : !OPEN.has(order.status)));

  const columns = useMemo<ColumnDef<Order>[]>(() => {
    const shared: ColumnDef<Order>[] = [
      {
        accessorKey: "created_at",
        header: "Giờ",
        cell: ({ row }) => (
          <span className="text-xs text-text-dim">
            {(row.getValue("created_at") as Date).toLocaleTimeString("vi-VN")}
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
        accessorKey: "order_type",
        header: "Loại",
        cell: ({ row }) => (
          <span className="text-text-dim">{row.getValue("order_type") === "limit" ? "Limit" : "Market"}</span>
        ),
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
      {
        accessorKey: "status",
        header: "Trạng thái",
        cell: ({ row }) => <span className="text-xs text-text-dim">{statusLabel(String(row.getValue("status")))}</span>,
      },
    ];
    if (mode !== "open") return shared;
    shared.push({
      id: "actions",
      header: () => (
        <button
          type="button"
          className="text-xs text-down disabled:text-text-dim"
          disabled={rows.length === 0 || cancellingAll}
          onClick={() => setConfirm(true)}
        >
          Hủy tất cả
        </button>
      ),
      cell: ({ row }) => (
        <button
          type="button"
          className="text-xs text-text-dim hover:text-down disabled:opacity-40"
          disabled={cancellingOrders.has(row.original.id)}
          onClick={() => void cancelOrder(row.original.id)}
        >
          Hủy
        </button>
      ),
    });
    return shared;
  }, [mode, rows.length, cancellingAll, cancellingOrders, cancelOrder]);

  if (!isAuthenticated) {
    return <p className="p-4 text-sm text-text-dim">Đăng nhập để xem lệnh.</p>;
  }

  return (
    <div className="h-full">
      {confirm && (
        <div className="flex items-center justify-between gap-3 border-b border-line px-3 py-2 text-sm">
          <p>Hủy {rows.length} lệnh mở?</p>
          <div className="flex gap-2">
            <button type="button" className="text-text-dim" onClick={() => setConfirm(false)}>
              Để lại
            </button>
            <button
              type="button"
              className="text-down"
              onClick={() => {
                setConfirm(false);
                void cancelAllOrders();
              }}
            >
              Hủy {rows.length} lệnh
            </button>
          </div>
        </div>
      )}
      <DataTable
        columns={columns}
        data={rows}
        emptyMessage={mode === "open" ? "Chưa có lệnh mở" : "Chưa có lệnh trong lịch sử"}
      />
      {rows.length === 0 && mode === "open" && (
        <div className="px-3 pb-3">
          <Link href="/markets" className="text-sm text-brand">
            Chọn cặp để đặt lệnh
          </Link>
        </div>
      )}
    </div>
  );
}

function statusLabel(status: string): string {
  switch (status) {
    case "pending":
      return "Đang mở";
    case "partially_filled":
      return "Khớp một phần";
    case "filled":
      return "Đã khớp";
    case "cancelled":
      return "Đã hủy";
    default:
      return status;
  }
}
