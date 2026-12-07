"use client";

import { useExchangeStore } from "@/lib/store";
import { useUserBalances } from "@/lib/hooks";
import { formatAtoms } from "@/lib/money";

export default function WalletPage() {
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const tokens = useExchangeStore((state) => state.tokens);
  const balances = useUserBalances();
  const rows = [...balances].sort((a, b) => {
    if (a.token_ticker === "VND") return -1;
    if (b.token_ticker === "VND") return 1;
    return a.token_ticker.localeCompare(b.token_ticker);
  });

  return (
    <main className="mx-auto max-w-3xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="text-xl text-text">Ví</h1>
      <p className="mt-2 text-sm text-text-dim">Nạp và rút sẽ mở khi cổng tiền được bật.</p>
      {!isAuthenticated ? (
        <p className="mt-6 text-sm text-text">Đăng nhập để xem số dư.</p>
      ) : rows.length === 0 ? (
        <p className="mt-6 text-sm text-text">Chưa có số dư.</p>
      ) : (
        <table className="mt-6 w-full text-sm">
          <thead className="text-xs text-text-dim">
            <tr>
              <th className="py-2 text-left font-normal">Tài sản</th>
              <th className="py-2 text-right font-normal">Khả dụng</th>
              <th className="py-2 text-right font-normal">Đang khóa</th>
              <th className="py-2 text-right font-normal">Tổng</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((balance) => {
              const decimals = tokens[balance.token_ticker]?.decimals ?? 0;
              const total = (BigInt(balance.available) + BigInt(balance.locked)).toString();
              return (
                <tr key={balance.token_ticker} className="border-t border-line">
                  <td className="py-2">{balance.token_ticker}</td>
                  <td className="num py-2 text-[13px]">{formatAtoms(balance.available, decimals)}</td>
                  <td className="num py-2 text-[13px]">{formatAtoms(balance.locked, decimals)}</td>
                  <td className="num py-2 text-[13px]">{formatAtoms(total, decimals)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </main>
  );
}
