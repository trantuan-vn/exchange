"use client";

import { useMemo } from "react";
import { ColumnDef } from "@tanstack/react-table";
import Link from "next/link";
import { useExchangeStore } from "@/lib/store";
import { useUserBalances } from "@/lib/hooks";
import { DataTable } from "@/components/ui/data-table";
import { formatAtoms } from "@/lib/money";
import type { Balance } from "@/lib/types/exchange";

export function Balances() {
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const tokens = useExchangeStore((state) => state.tokens);
  const balances = useUserBalances();
  const rows = [...balances].sort((a, b) => {
    if (a.token_ticker === "VND") return -1;
    if (b.token_ticker === "VND") return 1;
    return a.token_ticker.localeCompare(b.token_ticker);
  });

  const columns = useMemo<ColumnDef<Balance>[]>(
    () => [
      { accessorKey: "token_ticker", header: "Tài sản" },
      {
        id: "available",
        header: () => <div className="text-right">Khả dụng</div>,
        cell: ({ row }) => (
          <div className="num text-[13px]">
            {formatAtoms(row.original.available, tokens[row.original.token_ticker]?.decimals ?? 0)}
          </div>
        ),
      },
      {
        id: "locked",
        header: () => <div className="text-right">Đang khóa</div>,
        cell: ({ row }) => (
          <div className="num text-[13px]">
            {formatAtoms(row.original.locked, tokens[row.original.token_ticker]?.decimals ?? 0)}
          </div>
        ),
      },
      {
        id: "total",
        header: () => <div className="text-right">Tổng</div>,
        cell: ({ row }) => {
          const decimals = tokens[row.original.token_ticker]?.decimals ?? 0;
          const total = (BigInt(row.original.available) + BigInt(row.original.locked)).toString();
          return <div className="num text-[13px]">{formatAtoms(total, decimals)}</div>;
        },
      },
    ],
    [tokens]
  );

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
    </div>
  );
}
