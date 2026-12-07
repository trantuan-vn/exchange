"use client";

import { useEffect, useState, type PointerEvent as ReactPointerEvent } from "react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { useUiStore } from "@/lib/ui-store";
import { formatAtoms, formatWhen } from "@/lib/money";
import { marketStatusLabel } from "@/lib/labels";
import { TradingViewChart } from "@/components/chart";
import { Orderbook } from "@/components/orderbook-panel";
import { TradePanel } from "@/components/trade-panel";
import { BottomPanel } from "@/components/bottom-panel";
import { tradeKeys } from "@/components/trade-panel/trade-keys";

type MobileTab = "chart" | "book" | "order";
type MidTab = "chart" | "book";

export function TradeScreen({ marketId }: { marketId: string }) {
  const client = useExchangeClient();
  const market = useExchangeStore((state) => state.markets[marketId]);
  const tokens = useExchangeStore((state) => state.tokens);
  const recent = useExchangeStore((state) => state.recentTrades);
  const bookWidth = useUiStore((state) => state.bookWidth);
  const bottomHeight = useUiStore((state) => state.bottomHeight);
  const setBookWidth = useUiStore((state) => state.setBookWidth);
  const setBottomHeight = useUiStore((state) => state.setBottomHeight);
  const resetLayout = useUiStore((state) => state.resetLayout);
  const openPairSearch = useUiStore((state) => state.openPairSearch);
  const pairSearchOpen = useUiStore((state) => state.pairSearchOpen);
  const closePairSearch = useUiStore((state) => state.closePairSearch);
  const [mobileTab, setMobileTab] = useState<MobileTab>("order");
  const [midTab, setMidTab] = useState<MidTab>("chart");
  const [menu, setMenu] = useState(false);
  const [keysOpen, setKeysOpen] = useState(false);
  const [ordersOpen, setOrdersOpen] = useState(false);
  const [feeLine, setFeeLine] = useState<string | null>(null);
  const [flash, setFlash] = useState<"up" | "down" | null>(null);
  const [seenPrice, setSeenPrice] = useState<string | null>(null);

  const quote = market ? tokens[market.quote_ticker] : undefined;
  const base = market ? tokens[market.base_ticker] : undefined;
  const lastAtoms = recent[0]?.price ?? null;

  useEffect(() => {
    if (!lastAtoms || lastAtoms === seenPrice) return;
    if (seenPrice) setFlash(BigInt(lastAtoms) >= BigInt(seenPrice) ? "up" : "down");
    setSeenPrice(lastAtoms);
    const timer = window.setTimeout(() => setFlash(null), 150);
    return () => window.clearTimeout(timer);
  }, [lastAtoms, seenPrice]);

  useEffect(() => {
    let cancelled = false;
    void client.rest
      .getFees(marketId)
      .then((fees) => {
        const next = fees.upcoming[0];
        if (cancelled) return;
        if (!next?.effective_at) {
          setFeeLine(null);
          return;
        }
        setFeeLine(`Từ ngày ${formatWhen(next.effective_at)}: maker ${next.maker_fee_bps} bps, taker ${next.taker_fee_bps} bps`);
      })
      .catch(() => {
        if (!cancelled) setFeeLine(null);
      });
    return () => {
      cancelled = true;
    };
  }, [client, marketId]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const typing = Boolean(
        target &&
          (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" || target.isContentEditable)
      );
      if (event.key === "Escape") {
        if (pairSearchOpen) closePairSearch();
        setMenu(false);
        setKeysOpen(false);
        return;
      }
      if (typing || event.metaKey || event.ctrlKey || event.altKey) return;
      const keys = tradeKeys();
      if (event.key === "/") {
        event.preventDefault();
        openPairSearch();
      } else if (event.key === "b" || event.key === "B") keys?.setSide("buy");
      else if (event.key === "s" || event.key === "S") keys?.setSide("sell");
      else if (event.key === "l" || event.key === "L") keys?.setOrderType("limit");
      else if (event.key === "m" || event.key === "M") keys?.setOrderType("market");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [closePairSearch, openPairSearch, pairSearchOpen]);

  if (!market || !quote || !base) {
    return <p className="p-4 text-sm text-text">Không có cặp này</p>;
  }

  const chartClass = `${mobileTab === "chart" ? "" : "max-lg:hidden"} ${midTab === "chart" ? "" : "lg:max-xl:hidden"}`;
  const bookClass = `${mobileTab === "book" ? "" : "max-lg:hidden"} ${midTab === "book" ? "" : "lg:max-xl:hidden"}`;

  return (
    <div
      className="flex h-[calc(100dvh-3rem)] flex-col overflow-hidden max-md:h-[calc(100dvh-3rem-56px-env(safe-area-inset-bottom))]"
      style={{ ["--book-width" as string]: `${bookWidth}px`, ["--bottom-height" as string]: `${bottomHeight}px` }}
    >
      <div className="flex h-10 shrink-0 items-center gap-3 overflow-hidden border-b border-line px-3">
        <button type="button" className="text-sm font-medium text-text" onClick={openPairSearch}>
          {market.id}
        </button>
        {market.investor_scope === "foreign_only" && <span className="text-xs text-text-dim">Nhà đầu tư nước ngoài</span>}
        <span className="text-xs text-text-dim">{marketStatusLabel(market.status)}</span>
        <span className={`num rounded px-1 text-xl font-semibold text-text ${flash === "up" ? "flash-up" : ""} ${flash === "down" ? "flash-down" : ""}`}>
          {lastAtoms ? formatAtoms(lastAtoms, quote.decimals) : "—"}
          <span className="ml-1 text-xs font-normal text-text-dim">{market.quote_ticker}</span>
        </span>
        <span className="num hidden text-[13px] text-text xl:inline">
          {formatAtoms(market.tick_size, quote.decimals)} <span className="text-text-dim">bước</span>
        </span>
        <span className="num hidden text-[13px] text-text xl:inline">
          {formatAtoms(market.lot_size, base.decimals)} <span className="text-text-dim">lô</span>
        </span>
        <span className="num hidden text-[13px] text-text xl:inline">
          {market.max_slippage_bps} <span className="text-text-dim">bps trần</span>
        </span>
        <span className="relative ml-auto">
          <button type="button" className="text-xs text-text-dim" onClick={() => setMenu((open) => !open)}>
            Menu
          </button>
          {menu && (
            <div className="absolute right-0 z-30 mt-1 w-56 rounded-lg border border-line bg-surface py-1 text-sm">
              <button
                type="button"
                className="block w-full px-3 py-2 text-left hover:bg-surface-2"
                onClick={() => {
                  resetLayout();
                  setMenu(false);
                }}
              >
                Đặt lại bố cục
              </button>
              <button type="button" className="block w-full px-3 py-2 text-left hover:bg-surface-2" onClick={() => setKeysOpen((open) => !open)}>
                Phím tắt
              </button>
              {keysOpen && <p className="px-3 py-2 text-xs text-text-dim">B mua, S bán, L limit, M market, / tìm cặp, Esc đóng.</p>}
            </div>
          )}
        </span>
      </div>
      {feeLine && <p className="shrink-0 border-b border-line px-3 py-1 text-xs text-text-dim">{feeLine}</p>}

      <div className="flex h-9 shrink-0 items-center border-b border-line px-2 lg:hidden">
        <PaneButton label="Đồ thị" on={mobileTab === "chart"} click={() => { setMobileTab("chart"); setMidTab("chart"); }} />
        <PaneButton label="Sổ" on={mobileTab === "book"} click={() => { setMobileTab("book"); setMidTab("book"); }} />
        <PaneButton label="Đặt lệnh" on={mobileTab === "order"} click={() => setMobileTab("order")} />
        <button type="button" className="ml-auto h-8 px-2 text-sm text-text" onClick={() => setOrdersOpen(true)}>
          Lệnh
        </button>
      </div>

      <div className="flex min-h-0 flex-1">
        <div className={`min-h-0 min-w-0 flex-1 flex-col xl:flex-row ${mobileTab === "order" ? "max-lg:hidden" : "flex"} lg:flex`}>
          <div className="hidden h-9 shrink-0 items-center border-b border-line px-2 lg:flex xl:hidden">
            <PaneButton label="Đồ thị" on={midTab === "chart"} click={() => setMidTab("chart")} />
            <PaneButton label="Sổ" on={midTab === "book"} click={() => setMidTab("book")} />
          </div>
          <div className={`min-h-0 min-w-0 flex-1 ${chartClass}`}>
            {market.status === "halt" && (
              <p className="border-b border-line bg-danger/15 px-3 py-2 text-sm text-text">
                Thị trường đang ngắt. Lệnh mở vẫn còn trên sổ.
              </p>
            )}
            <div className="h-full min-h-0">
              <TradingViewChart />
            </div>
          </div>
          <div className={`flex min-h-0 min-w-0 flex-1 xl:w-[var(--book-width)] xl:flex-none ${bookClass}`}>
            <div
              role="separator"
              aria-orientation="vertical"
              className="hidden w-1 shrink-0 cursor-col-resize bg-line xl:block"
              onPointerDown={(event) => drag(event, "x", bookWidth, setBookWidth)}
            />
            <div className="min-w-0 flex-1">
              <Orderbook />
            </div>
          </div>
        </div>
        <div className={`min-h-0 w-full flex-1 border-line lg:w-[360px] lg:flex-none lg:border-l ${mobileTab === "order" ? "" : "max-lg:hidden"}`}>
          <TradePanel />
        </div>
      </div>

      <div
        className={`shrink-0 border-t border-line lg:h-[var(--bottom-height)] ${
          ordersOpen
            ? "max-lg:fixed max-lg:inset-x-0 max-lg:bottom-[calc(56px+env(safe-area-inset-bottom))] max-lg:z-30 max-lg:h-[80%] max-lg:bg-canvas"
            : "max-lg:hidden"
        }`}
      >
        <div
          role="separator"
          aria-orientation="horizontal"
          className="hidden h-1 cursor-row-resize bg-line lg:block"
          onPointerDown={(event) => drag(event, "y", bottomHeight, setBottomHeight)}
        />
        {ordersOpen && (
          <button type="button" className="h-8 px-3 text-sm text-text-dim lg:hidden" onClick={() => setOrdersOpen(false)}>
            Đóng
          </button>
        )}
        <div className="h-[calc(100%-4px)] min-h-0">
          <BottomPanel sheet={ordersOpen} />
        </div>
      </div>
    </div>
  );
}

function PaneButton({ label, on, click, className }: { label: string; on: boolean; click: () => void; className?: string }) {
  return (
    <button type="button" className={`h-8 px-2 text-sm ${className ?? ""} ${on ? "text-text" : "text-text-dim"}`} onClick={click}>
      {label}
    </button>
  );
}

function drag(event: ReactPointerEvent<HTMLDivElement>, axis: "x" | "y", start: number, set: (value: number) => void) {
  event.preventDefault();
  const origin = axis === "x" ? event.clientX : event.clientY;
  const move = (next: PointerEvent) => {
    const delta = (axis === "x" ? next.clientX : next.clientY) - origin;
    set(start - delta);
  };
  const up = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}
