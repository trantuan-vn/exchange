"use client";

import { useState, useEffect } from "react";
import { ThemeProvider } from "./theme-provider";
import { TurnkeyProviderWrapper } from "./turnkey-provider";
import { LoadingScreen } from "@/components/LoadingScreen";
import { useExchangeStore } from "@/lib/store";

export function Providers({ children }: { children: React.ReactNode }) {
  const [isInitialLoad, setIsInitialLoad] = useState(true);
  const markets = useExchangeStore((state) => state.markets);
  const tokens = useExchangeStore((state) => state.tokens);

  // Ensure loading screen shows for minimum time
  useEffect(() => {
    if (Object.keys(markets).length > 0 && Object.keys(tokens).length > 0) {
      setIsInitialLoad(false);
    }
  }, [markets, tokens]);

  useEffect(() => {
    const timer = setTimeout(() => setIsInitialLoad(false), 1500);
    return () => clearTimeout(timer);
  }, []);

  return (
    <ThemeProvider
      attribute="class"
      defaultTheme="dark"
      enableSystem={false}
      storageKey="exchange.theme"
      disableTransitionOnChange
    >
      <TurnkeyProviderWrapper>
        <LoadingScreen isLoading={isInitialLoad} />
        {children}
      </TurnkeyProviderWrapper>
    </ThemeProvider>
  );
}
