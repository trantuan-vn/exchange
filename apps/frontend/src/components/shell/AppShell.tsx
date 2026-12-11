"use client";

import { useEffect } from "react";
import { useMarkets } from "@/lib/hooks";
import { useExchangeStore } from "@/lib/store";
import { readStoredLocale, useUiStore } from "@/lib/ui-store";
import { useAccountProfile } from "@/lib/useAccountProfile";
import { BrandMark } from "./BrandMark";
import { SiteFooter } from "./SiteFooter";
import { DocumentMeta } from "./DocumentMeta";
import { HeaderActions } from "./HeaderActions";
import { MainNav } from "./MainNav";
import { MobileTabBar } from "./MobileTabBar";
import { PairSearch } from "./PairSearch";
import { useT } from "@/lib/i18n";

export function AppShell({ children }: { children: React.ReactNode }) {
  useMarkets();
  useAccountProfile();
  const t = useT();
  const markets = useExchangeStore((state) => state.markets);
  const selectedMarketId = useExchangeStore((state) => state.selectedMarketId);
  const locale = useUiStore((state) => state.locale);
  const setLocale = useUiStore((state) => state.setLocale);

  useEffect(() => {
    const stored = readStoredLocale();
    if (stored !== useUiStore.getState().locale) setLocale(stored);
  }, [setLocale]);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  const list = Object.values(markets);
  const tradeId =
    (selectedMarketId && markets[selectedMarketId] ? selectedMarketId : null) ||
    list.find((market) => market.id === "BTC/VND")?.id ||
    list[0]?.id;
  const tradeHref = tradeId ? `/trade/${tradeId}` : "/markets";

  return (
    <div className="flex min-h-dvh flex-col bg-canvas text-text">
      <DocumentMeta />
      <header className="sticky top-0 z-40 flex h-12 items-center gap-3 border-b border-line bg-canvas/95 px-3 backdrop-blur-sm">
        <BrandMark wordmark={t("brand.name")} />
        <MainNav tradeHref={tradeHref} />
        <HeaderActions />
      </header>
      <PairSearch />
      <div className="flex flex-1 flex-col">{children}</div>
      <SiteFooter tradeHref={tradeHref} />
      <MobileTabBar tradeHref={tradeHref} />
    </div>
  );
}
