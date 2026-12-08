import type { ExchangeDatafeed } from "@/components/chart/tradingview-datafeed";
import type { Locale } from "@/lib/ui-store";

import type {
  ChartingLibraryWidgetOptions,
  LanguageCode,
  ResolutionString,
  ThemeName,
} from "../../../public/vendor/trading-view/charting_library";

const darkLoading = { backgroundColor: "#101412", foregroundColor: "#e8eee9" };
const lightLoading = { backgroundColor: "#f4f6f5", foregroundColor: "#1a211d" };

const candleOverrides = (theme: ThemeName) => {
  const up = theme === "light" ? "#0F9F6E" : "#3DDC97";
  const down = theme === "light" ? "#D04A42" : "#E36A62";
  return {
    "paneProperties.background": theme === "light" ? "#f4f6f5" : "#101412",
    "paneProperties.backgroundType": "solid" as const,
    "paneProperties.vertGridProperties.color": theme === "light" ? "#e2e8e4" : "#1e2521",
    "paneProperties.horzGridProperties.color": theme === "light" ? "#e2e8e4" : "#1e2521",
    "scalesProperties.textColor": theme === "light" ? "#6b756f" : "#8e9992",
    "scalesProperties.lineColor": theme === "light" ? "#d5dcd8" : "#2a322e",
    "mainSeriesProperties.candleStyle.upColor": up,
    "mainSeriesProperties.candleStyle.downColor": down,
    "mainSeriesProperties.candleStyle.wickUpColor": up,
    "mainSeriesProperties.candleStyle.wickDownColor": down,
    "mainSeriesProperties.candleStyle.borderUpColor": up,
    "mainSeriesProperties.candleStyle.borderDownColor": down,
  };
};

export function chartOverrides(theme: ThemeName) {
  return candleOverrides(theme);
}

export function chartStudiesOverrides(theme: ThemeName) {
  return {
    "volume.volume.color.0": theme === "light" ? "#D04A42" : "#E36A62",
    "volume.volume.color.1": theme === "light" ? "#0F9F6E" : "#3DDC97",
    "volume.volume.transparency": 60,
  };
}

/**
 * TradingView chart configuration.
 * Uses built-in light/dark themes (no custom_themes) so chrome/axes switch correctly.
 */
export function getChartConfig(
  symbol: string,
  datafeed: ExchangeDatafeed,
  container: HTMLElement,
  theme: ThemeName = "dark",
  locale: Locale = "vi"
): ChartingLibraryWidgetOptions {
  return {
    symbol,
    datafeed,
    interval: "1" as ResolutionString,
    container,
    library_path: "/vendor/trading-view/",
    locale: (locale === "en" ? "en" : "vi") as LanguageCode,
    disabled_features: [
      "use_localstorage_for_settings",
      "volume_force_overlay",
      "header_symbol_search",
      "symbol_search_hot_key",
    ],
    enabled_features: ["side_toolbar_in_fullscreen_mode"],
    fullscreen: false,
    autosize: true,
    theme,
    loading_screen: theme === "light" ? lightLoading : darkLoading,
    overrides: candleOverrides(theme),
    studies_overrides: chartStudiesOverrides(theme),
    time_frames: [
      { text: "1m", resolution: "1" as ResolutionString, description: "1 Minute" },
      { text: "5m", resolution: "5" as ResolutionString, description: "5 Minutes" },
      { text: "15m", resolution: "15" as ResolutionString, description: "15 Minutes" },
      { text: "1h", resolution: "60" as ResolutionString, description: "1 Hour" },
      { text: "4h", resolution: "240" as ResolutionString, description: "4 Hours" },
      { text: "1D", resolution: "D" as ResolutionString, description: "1 Day" },
    ],
  };
}
