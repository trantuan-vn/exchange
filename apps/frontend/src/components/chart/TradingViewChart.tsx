"use client";

import { useEffect, useRef, useState } from "react";
import { useExchangeStore } from "@/lib/store";
import { ExchangeDatafeed } from "@/components/chart/tradingview-datafeed";
import { useOrderLines } from "./useOrderLines";
import { getChartConfig } from "./chartConfig";

import type {
  IChartingLibraryWidget,
  ChartingLibraryWidgetOptions,
} from "../../../public/vendor/trading-view/charting_library";

declare global {
  interface Window {
    TradingView?: {
      widget: new (options: ChartingLibraryWidgetOptions) => IChartingLibraryWidget;
    };
  }
}

export function TradingViewChart() {
  const containerRef = useRef<HTMLDivElement>(null);
  const widgetRef = useRef<IChartingLibraryWidget | null>(null);
  const datafeedRef = useRef<ExchangeDatafeed | null>(null);
  const selectedMarketId = useExchangeStore((state) => state.selectedMarketId);
  const [isChartReady, setIsChartReady] = useState(false);

  // Manage order lines overlay (orders are subscribed to at the page level)
  useOrderLines(widgetRef, isChartReady);

  useEffect(() => {
    const container = containerRef.current;
    if (!container || !selectedMarketId) return;
    if (typeof window === "undefined" || !window.TradingView) return;

    if (!datafeedRef.current) datafeedRef.current = new ExchangeDatafeed();
    let cancelled = false;

    const start = () => {
      if (cancelled || widgetRef.current || container.clientWidth === 0 || !window.TradingView) return;
      try {
        const widget = new window.TradingView.widget(
          getChartConfig(selectedMarketId, datafeedRef.current!, container)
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
    start();

    return () => {
      cancelled = true;
      observer.disconnect();
      widgetRef.current?.remove();
      widgetRef.current = null;
      setIsChartReady(false);
    };
  }, [selectedMarketId]);

  if (!selectedMarketId) {
    return (
      <div className="flex h-full items-center justify-center">
        <p className="text-sm text-text-dim">Chọn một cặp để xem đồ thị</p>
      </div>
    );
  }

  return (
    <div className="h-full w-full bg-canvas">
      <div ref={containerRef} className="h-full w-full" />
    </div>
  );
}
