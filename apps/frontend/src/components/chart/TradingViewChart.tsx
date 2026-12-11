"use client";

import { useEffect, useRef, useState } from "react";
import { useTheme } from "next-themes";
import { useExchangeStore } from "@/lib/store";
import { useUiStore } from "@/lib/ui-store";
import { useT } from "@/lib/i18n";
import { ExchangeDatafeed } from "@/components/chart/tradingview-datafeed";
import { useOrderLines } from "./useOrderLines";
import { getChartConfig } from "./chartConfig";

import type {
  IChartingLibraryWidget,
  ChartingLibraryWidgetOptions,
  ThemeName,
} from "../../../public/vendor/trading-view/charting_library";

declare global {
  interface Window {
    TradingView?: {
      widget: new (options: ChartingLibraryWidgetOptions) => IChartingLibraryWidget;
    };
  }
}

const CHART_LIB = "/vendor/trading-view/charting_library.standalone.js";

function loadChartLibrary(): Promise<void> {
  if (typeof window === "undefined") return Promise.resolve();
  if (window.TradingView) return Promise.resolve();
  const existing = document.querySelector<HTMLScriptElement>(`script[src="${CHART_LIB}"]`);
  if (existing) {
    return new Promise((resolve, reject) => {
      if (window.TradingView) {
        resolve();
        return;
      }
      existing.addEventListener("load", () => resolve(), { once: true });
      existing.addEventListener("error", () => reject(new Error("chart library failed to load")), { once: true });
    });
  }
  return new Promise((resolve, reject) => {
    const script = document.createElement("script");
    script.src = CHART_LIB;
    script.async = true;
    script.onload = () => resolve();
    script.onerror = () => reject(new Error("chart library failed to load"));
    document.head.appendChild(script);
  });
}

export function TradingViewChart() {
  const t = useT();
  const containerRef = useRef<HTMLDivElement>(null);
  const widgetRef = useRef<IChartingLibraryWidget | null>(null);
  const datafeedRef = useRef<ExchangeDatafeed | null>(null);
  const selectedMarketId = useExchangeStore((state) => state.selectedMarketId);
  const locale = useUiStore((state) => state.locale);
  const { resolvedTheme } = useTheme();
  const chartTheme: ThemeName = resolvedTheme === "light" ? "light" : "dark";
  const [mounted, setMounted] = useState(false);
  const [isChartReady, setIsChartReady] = useState(false);
  const [hasBars, setHasBars] = useState<boolean | null>(null);

  useOrderLines(widgetRef, isChartReady);

  useEffect(() => {
    setMounted(true);
  }, []);

  useEffect(() => {
    if (!datafeedRef.current) datafeedRef.current = new ExchangeDatafeed();
    const datafeed = datafeedRef.current;
    return datafeed.onEmptyChange((empty) => setHasBars(!empty));
  }, []);

  // Recreate the widget when market, theme, or locale changes so chrome/axes
  // pick up TradingView's built-in light theme instead of a partial override.
  useEffect(() => {
    if (!mounted) return;
    const container = containerRef.current;
    if (!container || !selectedMarketId) return;

    if (!datafeedRef.current) datafeedRef.current = new ExchangeDatafeed();
    let cancelled = false;
    setIsChartReady(false);
    setHasBars(null);

    const start = () => {
      if (cancelled || widgetRef.current || container.clientWidth === 0 || !window.TradingView) return;
      try {
        const widget = new window.TradingView.widget(
          getChartConfig(selectedMarketId, datafeedRef.current!, container, chartTheme, locale)
        );
        widgetRef.current = widget;
        widget.onChartReady(() => {
          if (cancelled) return;
          widget.activeChart().setChartType(1);
          setIsChartReady(true);
        });
      } catch (error) {
        console.error("[TradingView] Failed to create widget:", error);
      }
    };

    const observer = new ResizeObserver(start);
    observer.observe(container);
    void loadChartLibrary()
      .then(() => {
        if (!cancelled) start();
      })
      .catch((error: unknown) => {
        console.error("[TradingView] Failed to load the chart library:", error);
      });

    return () => {
      cancelled = true;
      observer.disconnect();
      widgetRef.current?.remove();
      widgetRef.current = null;
      setIsChartReady(false);
    };
  }, [selectedMarketId, chartTheme, locale, mounted]);

  if (!selectedMarketId) {
    return (
      <div className="flex h-full items-center justify-center bg-canvas">
        <p className="text-sm text-text-dim">Chọn một cặp để xem đồ thị</p>
      </div>
    );
  }

  return (
    <div className="relative h-full w-full bg-canvas">
      <div ref={containerRef} className="h-full w-full" />
      {hasBars === false && (
        <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center bg-canvas/80">
          <div className="max-w-xs px-4 text-center">
            <p className="text-sm font-medium text-text">{t("chart.empty")}</p>
            <p className="mt-1 text-xs text-text-dim">{t("chart.emptyHint")}</p>
          </div>
        </div>
      )}
    </div>
  );
}
