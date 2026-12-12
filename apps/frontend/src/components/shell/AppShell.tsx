"use client";

import { useEffect, useState } from "react";
import { usePathname } from "next/navigation";
import { useMarkets } from "@/lib/hooks";
import { useExchangeStore } from "@/lib/store";
import { readStoredLocale, useUiStore } from "@/lib/ui-store";
import { useAccountProfile } from "@/lib/useAccountProfile";
import { cn } from "@/lib/utils";
import { useT } from "@/lib/i18n";
import { getApiUrl } from "@/lib/api";
import { BrandMark } from "./BrandMark";
import { SiteFooter } from "./SiteFooter";
import { DocumentMeta } from "./DocumentMeta";
import { HeaderActions } from "./HeaderActions";
import { MainNav } from "./MainNav";
import { MobileTabBar } from "./MobileTabBar";
import { pageFrameClass } from "./PageFrame";
import { PairSearch } from "./PairSearch";

export function AppShell({ children }: { children: React.ReactNode }) {
  useMarkets();
  useAccountProfile();
  const t = useT();
  const markets = useExchangeStore((state) => state.markets);
  const selectedMarketId = useExchangeStore((state) => state.selectedMarketId);
  const locale = useUiStore((state) => state.locale);
  const setLocale = useUiStore((state) => state.setLocale);
  const pathname = usePathname();
  const terminal = pathname.startsWith("/trade");

  useEffect(() => {
    const stored = readStoredLocale();
    if (stored !== useUiStore.getState().locale) setLocale(stored);
  }, [setLocale]);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  const [venueBlocked, setVenueBlocked] = useState(false);
  useEffect(() => {
    const expected = process.env.NEXT_PUBLIC_VENUE_ID;
    if (!expected) return;
    let cancelled = false;
    fetch(`${getApiUrl()}/api/venue`)
      .then((response) => (response.ok ? response.json() : Promise.reject()))
      .then((body: { venue_id?: string }) => {
        if (!cancelled && body.venue_id !== expected) setVenueBlocked(true);
      })
      .catch(() => {
        if (!cancelled) setVenueBlocked(true);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const list = Object.values(markets);
  const tradeId =
    (selectedMarketId && markets[selectedMarketId] ? selectedMarketId : null) ||
    list.find((market) => market.id === "BTC/VND")?.id ||
    list[0]?.id;
  const tradeHref = tradeId ? `/trade/${tradeId}` : "/markets";

  return (
    <div className="flex min-h-dvh flex-col bg-canvas text-text">
      <DocumentMeta />
      <header className="sticky top-0 z-40 border-b border-line bg-canvas/90 backdrop-blur-md">
        <div className={cn(pageFrameClass, "flex h-12 items-center gap-3")}>
          <BrandMark wordmark={t("brand.name")} />
          <MainNav tradeHref={tradeHref} />
          <HeaderActions />
        </div>
      </header>
      <PairSearch />
      <div className="flex min-h-0 flex-1 flex-col">
        {venueBlocked ? (
          <p className="mx-auto max-w-lg px-4 py-16 text-sm text-text-dim">
            This build is for a different book. Orders are not sent.
          </p>
        ) : (
          children
        )}
      </div>
      {terminal ? null : <SiteFooter tradeHref={tradeHref} />}
      <MobileTabBar tradeHref={tradeHref} />
    </div>
  );
}
