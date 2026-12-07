"use client";

import { useState } from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useMarkets } from "@/lib/hooks";
import { useExchangeStore } from "@/lib/store";
import { useUiStore } from "@/lib/ui-store";
import { useAccountProfile } from "@/lib/useAccountProfile";
import { AccountChip } from "./AccountChip";
import { PairSearch } from "./PairSearch";

export function AppShell({ children }: { children: React.ReactNode }) {
  useMarkets();
  useAccountProfile();
  const pathname = usePathname();
  const markets = useExchangeStore((state) => state.markets);
  const selectedMarketId = useExchangeStore((state) => state.selectedMarketId);
  const openPairSearch = useUiStore((state) => state.openPairSearch);
  const [moreOpen, setMoreOpen] = useState(false);

  const list = Object.values(markets);
  const tradeId =
    (selectedMarketId && markets[selectedMarketId] ? selectedMarketId : null) ||
    list.find((market) => market.id === "BTC/VND")?.id ||
    list[0]?.id;
  const tradeHref = tradeId ? `/trade/${tradeId}` : "/markets";

  const desktop = [
    { href: "/markets", label: "Thị trường", active: pathname === "/markets" },
    { href: tradeHref, label: "Giao dịch", active: pathname.startsWith("/trade") },
    { href: "/wallet", label: "Ví", active: pathname === "/wallet" },
    { href: "/orders", label: "Lệnh", active: pathname === "/orders" },
  ];

  const mobile = [
    { href: "/markets", label: "Thị trường", active: pathname === "/markets" },
    { href: tradeHref, label: "Giao dịch", active: pathname.startsWith("/trade") },
    { href: "/wallet", label: "Ví", active: pathname === "/wallet" },
    { href: "/account", label: "Tài khoản", active: pathname === "/account" },
  ];

  return (
    <div className="min-h-dvh bg-canvas text-text">
      <header className="relative sticky top-0 z-40 flex h-12 items-center gap-3 border-b border-line bg-canvas px-3">
        <Link href="/" className="shrink-0 text-sm font-medium text-brand">
          Sàn giao dịch
        </Link>
        <nav className="hidden min-w-0 flex-1 items-center justify-center gap-1 md:flex">
          {desktop.map((item) => (
            <Link
              key={item.label}
              href={item.href}
              className={`px-3 py-2 text-sm ${item.active ? "text-text" : "text-text-dim"}`}
            >
              {item.label}
            </Link>
          ))}
          <div className="relative">
            <button
              type="button"
              className={`px-3 py-2 text-sm ${pathname === "/fees" ? "text-text" : "text-text-dim"}`}
              onClick={() => setMoreOpen((value) => !value)}
            >
              Thêm
            </button>
            {moreOpen && (
              <div className="absolute left-0 z-50 mt-1 w-36 rounded-lg border border-line bg-surface py-1 text-sm">
                <Link href="/fees" className="block px-3 py-2 hover:bg-surface-2" onClick={() => setMoreOpen(false)}>
                  Phí
                </Link>
              </div>
            )}
          </div>
        </nav>
        <div className="ml-auto flex items-center gap-2">
          <button
            type="button"
            className="h-8 rounded-md border border-line bg-surface-2 px-3 text-sm text-text-dim md:hidden"
            onClick={() => setMoreOpen((value) => !value)}
          >
            Thêm
          </button>
          {moreOpen && (
            <div className="absolute right-3 top-12 z-50 w-36 rounded-lg border border-line bg-surface py-1 text-sm md:hidden">
              <Link href="/fees" className="block px-3 py-2 hover:bg-surface-2" onClick={() => setMoreOpen(false)}>
                Phí
              </Link>
            </div>
          )}
          <button
            type="button"
            className="h-8 rounded-md border border-line bg-surface-2 px-3 text-sm text-text-dim"
            onClick={openPairSearch}
          >
            Tìm cặp
          </button>
          <AccountChip />
        </div>
      </header>
      <PairSearch />
      {children}
      <nav className="fixed inset-x-0 bottom-0 z-40 border-t border-line bg-canvas pb-[env(safe-area-inset-bottom)] md:hidden">
        <ul className="grid h-14 grid-cols-4">
          {mobile.map((item) => (
            <li key={item.label}>
              <Link
                href={item.href}
                className={`flex h-14 items-center justify-center border-t-2 text-sm ${
                  item.active ? "border-brand text-text" : "border-transparent text-text-dim"
                }`}
              >
                {item.label}
              </Link>
            </li>
          ))}
        </ul>
      </nav>
    </div>
  );
}
