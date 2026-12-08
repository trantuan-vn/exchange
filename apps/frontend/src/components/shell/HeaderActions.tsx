"use client";

import { Search } from "lucide-react";
import { useT } from "@/lib/i18n";
import { useUiStore } from "@/lib/ui-store";
import { AccountChip } from "./AccountChip";
import { SettingsMenu } from "./SettingsMenu";

export function HeaderActions() {
  const t = useT();
  const openPairSearch = useUiStore((state) => state.openPairSearch);

  return (
    <div className="ml-auto flex items-center gap-2">
      <button
        type="button"
        className="inline-flex h-8 items-center gap-2 rounded-md border border-line bg-surface-2 px-2.5 text-sm text-text-dim transition-colors duration-150 hover:text-text"
        onClick={openPairSearch}
      >
        <Search className="h-3.5 w-3.5" />
        <span className="hidden sm:inline">{t("nav.searchPair")}</span>
        <kbd className="hidden rounded border border-line px-1 text-[10px] text-text-dim md:inline">⌘K</kbd>
      </button>
      <SettingsMenu />
      <AccountChip />
    </div>
  );
}
