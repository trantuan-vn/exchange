"use client";

import { useEffect } from "react";
import { useT } from "@/lib/i18n";
import { useUiStore } from "@/lib/ui-store";

const DESCRIPTION = {
  vi: "Sàn giao dịch tài sản mã hóa bằng VND",
  en: "Crypto exchange settled in VND",
} as const;

/** Keep browser tab title + favicon in sync with the active locale. */
export function DocumentMeta() {
  const t = useT();
  const locale = useUiStore((state) => state.locale);

  useEffect(() => {
    const title = t("brand.name");
    document.title = title;

    const description =
      document.querySelector('meta[name="description"]') ??
      (() => {
        const meta = document.createElement("meta");
        meta.setAttribute("name", "description");
        document.head.appendChild(meta);
        return meta;
      })();
    description.setAttribute("content", DESCRIPTION[locale]);

    const href = locale === "en" ? "/favicon-en.svg" : "/favicon-vi.svg";
    let icon = document.querySelector<HTMLLinkElement>('link[rel="icon"][data-locale-icon="1"]');
    if (!icon) {
      icon = document.createElement("link");
      icon.rel = "icon";
      icon.type = "image/svg+xml";
      icon.dataset.localeIcon = "1";
      document.head.appendChild(icon);
    }
    icon.href = href;

    // Drop stale generated/static icons so the locale SVG wins.
    document
      .querySelectorAll<HTMLLinkElement>('link[rel="icon"]:not([data-locale-icon="1"])')
      .forEach((node) => node.remove());
  }, [locale, t]);

  return null;
}
