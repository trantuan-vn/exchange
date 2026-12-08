"use client";

import { useEffect, useRef, useState } from "react";
import Link from "next/link";
import { useTheme } from "next-themes";
import { Globe, Moon, Percent, Settings, Sun, User } from "lucide-react";
import { useT } from "@/lib/i18n";
import { useUiStore, type Locale } from "@/lib/ui-store";
import { cn } from "@/lib/utils";

export function SettingsMenu() {
  const t = useT();
  const locale = useUiStore((state) => state.locale);
  const setLocale = useUiStore((state) => state.setLocale);
  const { theme, setTheme, resolvedTheme } = useTheme();
  const [open, setOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointer = (event: MouseEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onPointer);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onPointer);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const currentTheme = resolvedTheme ?? theme ?? "dark";

  return (
    <div className="relative" ref={menuRef}>
      <button
        type="button"
        aria-label={t("nav.settings")}
        aria-expanded={open}
        className={cn(
          "inline-flex h-8 w-8 items-center justify-center rounded-md border border-line bg-surface-2 text-text-dim transition-colors duration-150 hover:text-text",
          open && "text-text"
        )}
        onClick={() => setOpen((value) => !value)}
      >
        <Settings className="h-4 w-4" />
      </button>
      {open && (
        <div className="absolute right-0 z-50 mt-1 w-56 rounded-lg border border-line bg-surface py-2 text-sm">
          <div className="px-3 pb-2">
            <p className="mb-1.5 text-xs text-text-dim">{t("settings.theme")}</p>
            <div className="grid grid-cols-2 gap-1">
              <ThemeBtn
                active={currentTheme === "dark"}
                label={t("settings.theme.dark")}
                icon={<Moon className="h-3.5 w-3.5" />}
                onClick={() => setTheme("dark")}
              />
              <ThemeBtn
                active={currentTheme === "light"}
                label={t("settings.theme.light")}
                icon={<Sun className="h-3.5 w-3.5" />}
                onClick={() => setTheme("light")}
              />
            </div>
          </div>
          <div className="border-t border-line px-3 py-2">
            <p className="mb-1.5 text-xs text-text-dim">{t("settings.language")}</p>
            <div className="grid grid-cols-2 gap-1">
              <LocaleBtn active={locale === "vi"} label="VI" onClick={() => setLocale("vi" satisfies Locale)} />
              <LocaleBtn active={locale === "en"} label="EN" onClick={() => setLocale("en" satisfies Locale)} />
            </div>
          </div>
          <div className="border-t border-line py-1">
            <Link
              href="/account"
              className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2"
              onClick={() => setOpen(false)}
            >
              <User className="h-3.5 w-3.5 text-text-dim" />
              {t("settings.profile")}
            </Link>
            <Link
              href="/fees"
              className="flex items-center gap-2 px-3 py-2 text-text hover:bg-surface-2"
              onClick={() => setOpen(false)}
            >
              <Percent className="h-3.5 w-3.5 text-text-dim" />
              {t("settings.fees")}
            </Link>
            <div className="flex items-center gap-2 px-3 py-2 text-text-dim">
              <Globe className="h-3.5 w-3.5" />
              <span className="text-xs">{locale.toUpperCase()}</span>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function ThemeBtn({
  active,
  label,
  icon,
  onClick,
}: {
  active: boolean;
  label: string;
  icon: React.ReactNode;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className={cn(
        "inline-flex h-8 items-center justify-center gap-1.5 rounded-md text-xs transition-colors duration-150",
        active ? "bg-brand/15 text-brand" : "bg-surface-2 text-text-dim hover:text-text"
      )}
      onClick={onClick}
    >
      {icon}
      {label}
    </button>
  );
}

function LocaleBtn({ active, label, onClick }: { active: boolean; label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      className={cn(
        "inline-flex h-8 items-center justify-center rounded-md text-xs transition-colors duration-150",
        active ? "bg-brand/15 text-brand" : "bg-surface-2 text-text-dim hover:text-text"
      )}
      onClick={onClick}
    >
      {label}
    </button>
  );
}
