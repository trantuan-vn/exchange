"use client";

import { useEffect, useMemo, useState } from "react";
import { useRouter } from "next/navigation";
import { Search } from "lucide-react";
import { useExchangeStore } from "@/lib/store";
import { useUiStore } from "@/lib/ui-store";
import { useT } from "@/lib/i18n";

export function PairSearch() {
  const open = useUiStore((state) => state.pairSearchOpen);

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

  if (!open) return null;
  return <PairSearchDialog />;
}

function PairSearchDialog() {
  const router = useRouter();
  const t = useT();
  const close = useUiStore((state) => state.closePairSearch);
  const markets = useExchangeStore((state) => state.markets);
  const [query, setQuery] = useState("");
  const [miss, setMiss] = useState(false);

  const list = useMemo(() => Object.values(markets), [markets]);
  const suggestions = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return list.slice(0, 8);
    return list.filter((market) => market.id.toLowerCase().includes(needle)).slice(0, 8);
  }, [list, query]);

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
        aria-label={t("pair.search")}
        className="w-full max-w-md rounded-lg border border-line bg-surface p-3"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text-dim" />
          <input
            autoFocus
            value={query}
            placeholder={t("pair.placeholder")}
            className="h-10 w-full rounded-md border border-line bg-surface-2 py-2 pl-9 pr-16 text-sm text-text outline-none"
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
          <kbd className="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 rounded border border-line px-1.5 text-[10px] text-text-dim">
            Esc
          </kbd>
        </div>
        {miss && <p className="mt-2 px-1 text-sm text-text">{t("pair.none")}</p>}
        <ul className="mt-2 max-h-72 overflow-y-auto">
          {suggestions.map((market) => (
            <li key={market.id}>
              <button
                type="button"
                className="flex w-full items-center justify-between rounded-md px-2.5 py-2 text-left text-sm transition-colors duration-150 hover:bg-surface-2"
                onClick={() => go(market.id)}
              >
                <span className="font-medium text-text">{market.id}</span>
                {market.investor_scope === "foreign_only" && (
                  <span className="text-xs text-text-dim">{t("pair.foreign")}</span>
                )}
              </button>
            </li>
          ))}
          {suggestions.length === 0 && <li className="px-2.5 py-2 text-sm text-text-dim">{t("pair.none")}</li>}
        </ul>
      </div>
    </div>
  );
}
