import { create } from "zustand";

export type Locale = "vi" | "en";

interface UiState {
  pairSearchOpen: boolean;
  openPairSearch: () => void;
  closePairSearch: () => void;
  bookWidth: number;
  bottomHeight: number;
  setBookWidth: (width: number) => void;
  setBottomHeight: (height: number) => void;
  resetLayout: () => void;
  locale: Locale;
  setLocale: (locale: Locale) => void;
}

const LAYOUT_KEY = "exchange.tradeLayout";
const LOCALE_KEY = "exchange.locale";
const DEFAULT_BOOK = 300;
const DEFAULT_BOTTOM = 280;

function readLayout(): { bookWidth: number; bottomHeight: number } {
  if (typeof window === "undefined") return { bookWidth: DEFAULT_BOOK, bottomHeight: DEFAULT_BOTTOM };
  try {
    const raw = window.localStorage.getItem(LAYOUT_KEY);
    if (!raw) return { bookWidth: DEFAULT_BOOK, bottomHeight: DEFAULT_BOTTOM };
    const parsed = JSON.parse(raw) as { bookWidth?: number; bottomHeight?: number };
    return {
      bookWidth: clamp(parsed.bookWidth ?? DEFAULT_BOOK, 220, 480),
      bottomHeight: clamp(parsed.bottomHeight ?? DEFAULT_BOTTOM, 200, 480),
    };
  } catch {
    return { bookWidth: DEFAULT_BOOK, bottomHeight: DEFAULT_BOTTOM };
  }
}

export function readStoredLocale(): Locale {
  if (typeof window === "undefined") return "vi";
  try {
    const raw = window.localStorage.getItem(LOCALE_KEY);
    return raw === "en" ? "en" : "vi";
  } catch {
    return "vi";
  }
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function writeLayout(bookWidth: number, bottomHeight: number) {
  window.localStorage.setItem(LAYOUT_KEY, JSON.stringify({ bookWidth, bottomHeight }));
}

export const useUiStore = create<UiState>((set, get) => {
  const initial = readLayout();
  return {
    pairSearchOpen: false,
    openPairSearch: () => set({ pairSearchOpen: true }),
    closePairSearch: () => set({ pairSearchOpen: false }),
    bookWidth: initial.bookWidth,
    bottomHeight: initial.bottomHeight,
    setBookWidth: (width) => {
      const bookWidth = clamp(width, 220, 480);
      writeLayout(bookWidth, get().bottomHeight);
      set({ bookWidth });
    },
    setBottomHeight: (height) => {
      const bottomHeight = clamp(height, 200, 480);
      writeLayout(get().bookWidth, bottomHeight);
      set({ bottomHeight });
    },
    resetLayout: () => {
      writeLayout(DEFAULT_BOOK, DEFAULT_BOTTOM);
      set({ bookWidth: DEFAULT_BOOK, bottomHeight: DEFAULT_BOTTOM });
    },
    locale: "vi",
    setLocale: (locale) => {
      window.localStorage.setItem(LOCALE_KEY, locale);
      set({ locale });
      if (typeof document !== "undefined") {
        document.documentElement.lang = locale;
      }
    },
  };
});
