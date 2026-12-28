"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import {
  BarChart3,
  Bot,
  Braces,
  ChevronDown,
  LifeBuoy,
  LineChart,
  Megaphone,
  Percent,
  Receipt,
  SlidersHorizontal,
  Wallet,
} from "lucide-react";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/utils";

type NavItem = { href: string; label: string; active: boolean; icon: React.ReactNode };

export function MainNav({ tradeHref }: { tradeHref: string }) {
  const pathname = usePathname();
  const t = useT();
  const [moreOpen, setMoreOpen] = useState(false);
  const moreRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setMoreOpen(false);
  }, [pathname]);

  const items: NavItem[] = [
    {
      href: "/markets",
      label: t("nav.markets"),
      active: pathname === "/markets",
      icon: <BarChart3 className="h-3.5 w-3.5" />,
    },
    {
      href: tradeHref,
      label: t("nav.trade"),
      active: pathname.startsWith("/trade"),
      icon: <LineChart className="h-3.5 w-3.5" />,
    },
    {
      href: "/wallet",
      label: t("nav.wallet"),
      active: pathname === "/wallet",
      icon: <Wallet className="h-3.5 w-3.5" />,
    },
    {
      href: "/orders",
      label: t("nav.orders"),
      active: pathname === "/orders",
      icon: <Receipt className="h-3.5 w-3.5" />,
    },
    {
      href: "/bots",
      label: t("nav.bots"),
      active: pathname.startsWith("/bots"),
      icon: <Bot className="h-3.5 w-3.5" />,
    },
  ];

  useEffect(() => {
    if (!moreOpen) return;
    const onPointer = (event: MouseEvent) => {
      if (!moreRef.current?.contains(event.target as Node)) setMoreOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMoreOpen(false);
    };
    window.addEventListener("mousedown", onPointer);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onPointer);
      window.removeEventListener("keydown", onKey);
    };
  }, [moreOpen]);

  return (
    <nav className="hidden min-w-0 flex-1 items-center justify-center gap-0.5 md:flex">
      {items.map((item) => (
        <Link
          key={item.label}
          href={item.href}
          className={cn(
            "inline-flex items-center gap-1.5 rounded-md px-3 py-2 text-sm transition-colors duration-150",
            item.active ? "bg-surface-2 text-text" : "text-text-dim hover:text-text"
          )}
        >
          {item.icon}
          {item.label}
        </Link>
      ))}
      <div className="relative" ref={moreRef}>
        <button
          type="button"
          className={cn(
            "inline-flex items-center gap-1 rounded-md px-3 py-2 text-sm transition-colors duration-150",
            pathname === "/fees" ||
              pathname.startsWith("/disclosures") ||
              pathname.startsWith("/support") ||
              pathname.startsWith("/developers") ||
              pathname === "/parameters" ||
              pathname === "/stats" ||
              moreOpen
              ? "bg-surface-2 text-text"
              : "text-text-dim hover:text-text"
          )}
          aria-expanded={moreOpen}
          onClick={() => setMoreOpen((value) => !value)}
        >
          {t("nav.more")}
          <ChevronDown className="h-3.5 w-3.5" />
        </button>
        {moreOpen && (
          <div className="absolute left-0 z-50 mt-1 w-44 rounded-lg border border-line bg-surface py-1 text-sm">
            <Link href="/parameters" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
              <SlidersHorizontal className="h-3.5 w-3.5 text-text-dim" />
              {t("nav.parameters")}
            </Link>
            <Link href="/stats" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
              <BarChart3 className="h-3.5 w-3.5 text-text-dim" />
              {t("nav.stats")}
            </Link>
            <Link href="/fees" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
              <Percent className="h-3.5 w-3.5 text-text-dim" />
              {t("nav.fees")}
            </Link>
            <Link href="/disclosures" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
              <Megaphone className="h-3.5 w-3.5 text-text-dim" />
              {t("nav.disclosures")}
            </Link>
            <Link href="/support" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
              <LifeBuoy className="h-3.5 w-3.5 text-text-dim" />
              {t("nav.support")}
            </Link>
            <Link href="/developers" className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2">
              <Braces className="h-3.5 w-3.5 text-text-dim" />
              {t("nav.api")}
            </Link>
          </div>
        )}
      </div>
    </nav>
  );
}
