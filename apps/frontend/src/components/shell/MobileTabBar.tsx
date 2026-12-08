"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { BarChart3, LineChart, UserRound, Wallet } from "lucide-react";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/utils";

export function MobileTabBar({ tradeHref }: { tradeHref: string }) {
  const pathname = usePathname();
  const t = useT();

  const items = [
    {
      href: "/markets",
      label: t("nav.markets"),
      active: pathname === "/markets",
      icon: BarChart3,
    },
    {
      href: tradeHref,
      label: t("nav.trade"),
      active: pathname.startsWith("/trade"),
      icon: LineChart,
    },
    {
      href: "/wallet",
      label: t("nav.wallet"),
      active: pathname === "/wallet",
      icon: Wallet,
    },
    {
      href: "/account",
      label: t("nav.account"),
      active: pathname === "/account",
      icon: UserRound,
    },
  ];

  return (
    <nav className="fixed inset-x-0 bottom-0 z-40 border-t border-line bg-canvas pb-[env(safe-area-inset-bottom)] md:hidden">
      <ul className="grid h-14 grid-cols-4">
        {items.map((item) => {
          const Icon = item.icon;
          return (
            <li key={item.label}>
              <Link
                href={item.href}
                className={cn(
                  "flex h-14 flex-col items-center justify-center gap-0.5 border-t-2 text-[11px]",
                  item.active ? "border-brand text-text" : "border-transparent text-text-dim"
                )}
              >
                <Icon className="h-4 w-4" />
                {item.label}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
