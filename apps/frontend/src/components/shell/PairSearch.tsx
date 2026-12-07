"use client";

import { useEffect, useMemo, useState } from "react";
import { useRouter } from "next/navigation";
import { useExchangeStore } from "@/lib/store";
import { useUiStore } from "@/lib/ui-store";

export function PairSearch() {
  const router = useRouter();
  const open = useUiStore((state) => state.pairSearchOpen);
  const close = useUiStore((state) => state.closePairSearch);
  const markets = useExchangeStore((state) => state.markets);
  const [query, setQuery] = useState("");
  const [miss, setMiss] = useState(false);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setMiss(false);
  }, [open]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        useUiStore.getState().openPairSearch();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const list = useMemo(() => Object.values(markets), [markets]);
  const suggestions = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return list.slice(0, 8);
    return list.filter((market) => market.id.toLowerCase().includes(needle)).slice(0, 8);
  }, [list, query]);

  if (!open) return null;

  const go = (id: string) => {
    const market = list.find((item) => item.id.toLowerCase() === id.trim().toLowerCase());
    if (!market) {
      setMiss(true);
      return;
    }
    close();
    router.push(`/trade/${market.id}`);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/50 px-4 pt-24" onMouseDown={close}>
      <div
        role="dialog"
        aria-label="Tìm cặp"
        className="w-full max-w-md rounded-lg border border-line bg-surface p-4"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <input
          autoFocus
          value={query}
          placeholder="BTC/VND"
          className="h-9 w-full rounded-md border border-line bg-surface-2 px-3 text-sm text-text outline-none"
          onChange={(event) => {
            setQuery(event.target.value);
            setMiss(false);
          }}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.preventDefault();
              close();
            }
            if (event.key === "Enter") {
              event.preventDefault();
              go(query);
            }
          }}
        />
        {miss && <p className="mt-2 text-sm text-text">Không có cặp này</p>}
        <ul className="mt-2">
          {suggestions.map((market) => (
            <li key={market.id}>
              <button
                type="button"
                className="flex w-full items-center justify-between rounded-md px-2 py-1.5 text-left text-sm hover:bg-surface-2"
                onClick={() => go(market.id)}
              >
                <span>{market.id}</span>
                {market.investor_scope === "foreign_only" && (
                  <span className="text-xs text-text-dim">Nhà đầu tư nước ngoài</span>
                )}
              </button>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
