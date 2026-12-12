"use client";

import { useEffect } from "react";
import { usePathname } from "next/navigation";
import { useT } from "@/lib/i18n";
import { useUiStore } from "@/lib/ui-store";

const DESCRIPTION = {
  vi: "Sàn giao dịch tài sản mã hóa bằng VND",
  en: "Crypto exchange settled in VND",
} as const;

/**
 * Keep browser tab title + favicon in sync with the active locale.
 * Head nodes rendered by Next metadata belong to React; removing them breaks
 * the next navigation commit, so only attributes and text are changed here.
 */
export function DocumentMeta() {
  const t = useT();
  const locale = useUiStore((state) => state.locale);
  const pathname = usePathname();
  const title = t("brand.name");

  useEffect(() => {
    const apply = () => {
      if (document.title !== title) document.title = title;
      document.querySelector('meta[name="description"]')?.setAttribute("content", DESCRIPTION[locale]);
    };
    apply();
    const titleEl = document.querySelector("title");
    const observer = titleEl ? new MutationObserver(apply) : null;
    if (titleEl && observer) observer.observe(titleEl, { childList: true, characterData: true, subtree: true });
    return () => observer?.disconnect();
  }, [locale, title, pathname]);

  return <link rel="icon" type="image/svg+xml" href={locale === "en" ? "/favicon-en.svg" : "/favicon-vi.svg"} />;
}
