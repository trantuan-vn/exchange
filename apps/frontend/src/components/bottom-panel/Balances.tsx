"use client";

import { useMemo, useState } from "react";
import { ColumnDef } from "@tanstack/react-table";
import Link from "next/link";
import { useExchangeStore } from "@/lib/store";
import { useUserBalances } from "@/lib/hooks";
import { DataTable } from "@/components/ui/data-table";
import { TransferDialog, type TransferTab } from "@/components/transfers/TransferDialog";
import { formatAtoms, sumAtoms } from "@/lib/money";
import type { Balance } from "@/lib/types/exchange";

export function Balances() {
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const tokens = useExchangeStore((state) => state.tokens);
  const balances = useUserBalances();
  const [transfer, setTransfer] = useState<{ token: string; tab: TransferTab } | null>(null);
  const [open, setOpen] = useState(false);
  const rows = [...balances].sort((a, b) => {
    if (a.token_ticker === "VND") return -1;
    if (b.token_ticker === "VND") return 1;
    return a.token_ticker.localeCompare(b.token_ticker);
  });

  const columns = useMemo<ColumnDef<Balance>[]>(() => {
    const amount = (id: "available" | "locked" | "withdrawing", header: string): ColumnDef<Balance> => ({
      id,
      header: () => <div className="text-right">{header}</div>,
      cell: ({ row }) => (
        <div className="num text-[13px]">
          {formatAtoms(row.original[id] ?? "0", tokens[row.original.token_ticker]?.decimals ?? 0)}
        </div>
      ),
    });
    return [
      { accessorKey: "token_ticker", header: "Tài sản" },
      amount("available", "Khả dụng"),
      amount("locked", "Đang khóa"),
      amount("withdrawing", "Đang rút"),
      {
        id: "total",
        header: () => <div className="text-right">Tổng</div>,
        cell: ({ row }) => {
          const decimals = tokens[row.original.token_ticker]?.decimals ?? 0;
          return (
            <div className="num text-[13px]">
              {formatAtoms(sumAtoms(row.original.available, row.original.locked, row.original.withdrawing), decimals)}
            </div>
          );
        },
      },
      {
        id: "actions",
        header: () => <span className="sr-only">Nạp và rút</span>,
        cell: ({ row }) => (
          <div className="flex justify-end gap-3 text-xs">
            <button
              type="button"
              className="text-brand"
              onClick={() => {
                setTransfer({ token: row.original.token_ticker, tab: "deposit" });
                setOpen(true);
              }}
            >
              Nạp
            </button>
            <button
              type="button"
              className="text-brand"
              onClick={() => {
                setTransfer({ token: row.original.token_ticker, tab: "withdraw" });
                setOpen(true);
              }}
            >
              Rút
            </button>
          </div>
        ),
      },
    ];
  }, [tokens]);

  if (!isAuthenticated) return <p className="p-4 text-sm text-text-dim">Đăng nhập để xem số dư.</p>;
  if (rows.length === 0) {
    return (
      <div className="p-4">
        <p className="text-sm text-text">Chưa có số dư.</p>
        <Link href="/markets" className="mt-2 inline-block text-sm text-brand">
          Xem các cặp
        </Link>
      </div>
    );
  }
  return (
    <div className="h-full">
      <DataTable columns={columns} data={rows} emptyMessage="Chưa có số dư" />
      <TransferDialog
        token={transfer?.token ?? null}
        initialTab={transfer?.tab ?? "deposit"}
        open={open}
        onOpenChange={setOpen}
      />
    </div>
  );
}
