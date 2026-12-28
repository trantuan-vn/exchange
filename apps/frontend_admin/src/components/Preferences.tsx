"use client";

import { useEffect, useState } from "react";
import { Moon, Sun } from "lucide-react";
import { useTheme } from "next-themes";
import { useI18n, type Locale } from "@/lib/i18n";
import { cn } from "@/lib/utils";

export function Preferences({ labeled = false }: { labeled?: boolean }) {
  const { t, locale, setLocale } = useI18n();
  const { theme, setTheme, resolvedTheme } = useTheme();
  const [mounted, setMounted] = useState(false);
  useEffect(() => setMounted(true), []);
  const current = mounted ? (resolvedTheme ?? theme ?? "dark") : "dark";

  return (
    <div className="flex items-center gap-1">
      <div
        className="flex rounded-md border border-line bg-surface p-0.5"
        role="group"
        aria-label={t("settings.theme")}
      >
        <Seg
          active={current === "dark"}
          label={t("settings.theme.dark")}
          icon={<Moon className="h-3.5 w-3.5" />}
          labeled={labeled}
          onClick={() => setTheme("dark")}
        />
        <Seg
          active={current === "light"}
          label={t("settings.theme.light")}
          icon={<Sun className="h-3.5 w-3.5" />}
          labeled={labeled}
          onClick={() => setTheme("light")}
        />
      </div>
      <div
        className="flex rounded-md border border-line bg-surface p-0.5"
        role="group"
        aria-label={t("settings.language")}
      >
        <TextSeg active={locale === "vi"} label="VI" onClick={() => setLocale("vi" satisfies Locale)} />
        <TextSeg active={locale === "en"} label="EN" onClick={() => setLocale("en" satisfies Locale)} />
      </div>
    </div>
  );
}

function Seg({
  active,
  label,
  icon,
  labeled,
  onClick,
}: {
  active: boolean;
  label: string;
  icon: React.ReactNode;
  labeled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={active}
      title={label}
      className={cn(
        "inline-flex h-7 items-center justify-center gap-1 rounded-[5px] px-1.5 text-xs transition-colors duration-150",
        active ? "bg-brand/15 text-brand" : "text-text-dim hover:text-text"
      )}
      onClick={onClick}
    >
      {icon}
      {labeled && <span>{label}</span>}
    </button>
  );
}

function TextSeg({ active, label, onClick }: { active: boolean; label: string; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-pressed={active}
      className={cn(
        "inline-flex h-7 min-w-7 items-center justify-center rounded-[5px] px-1.5 text-xs transition-colors duration-150",
        active ? "bg-brand/15 text-brand" : "text-text-dim hover:text-text"
      )}
      onClick={onClick}
    >
      {label}
    </button>
  );
}
