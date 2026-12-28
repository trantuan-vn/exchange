"use client";

import Link from "next/link";
import { useT } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { BrandMark } from "./BrandMark";
import { pageFrameClass } from "./PageFrame";

type FooterLink = { href: string; label: string };

export function SiteFooter({ tradeHref }: { tradeHref: string }) {
  const t = useT();
  const year = new Date().getFullYear();
  const columns: { title: string; links: FooterLink[] }[] = [
    {
      title: t("footer.col.product"),
      links: [
        { href: "/markets", label: t("nav.markets") },
        { href: tradeHref, label: t("nav.trade") },
        { href: "/wallet", label: t("nav.wallet") },
        { href: "/orders", label: t("nav.orders") },
        { href: "/parameters", label: t("nav.parameters") },
        { href: "/stats", label: t("nav.stats") },
      ],
    },
    {
      title: t("footer.col.info"),
      links: [
        { href: "/fees", label: t("nav.fees") },
        { href: "/disclosures", label: t("nav.disclosures") },
        { href: "/procedures", label: t("nav.procedures") },
        { href: "/learn", label: t("nav.learn") },
      ],
    },
    {
      title: t("footer.col.help"),
      links: [
        { href: "/support", label: t("nav.support") },
        { href: "/developers", label: t("nav.api") },
      ],
    },
  ];

  return (
    <footer className="mt-auto border-t border-line bg-surface">
      <div
        className={cn(
          pageFrameClass,
          "flex flex-col gap-6 py-5 lg:flex-row lg:items-start lg:justify-between lg:gap-16 lg:py-6"
        )}
      >
        <div className="max-w-xs shrink-0">
          <BrandMark wordmark={t("brand.name")} />
          <p className="mt-2 text-xs leading-5 text-text-dim">{t("home.tagline")}</p>
        </div>
        <nav aria-label="Footer" className="grid grid-cols-2 gap-x-8 gap-y-5 sm:grid-cols-3 lg:w-[28rem] lg:shrink-0">
          {columns.map((column) => (
            <div key={column.title}>
              <h2 className="text-xs text-text-dim">{column.title}</h2>
              <ul className="mt-2 space-y-1.5">
                {column.links.map((link) => (
                  <li key={link.label}>
                    <Link
                      href={link.href}
                      className="text-sm text-text transition-colors duration-150 hover:text-brand"
                    >
                      {link.label}
                    </Link>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </nav>
      </div>
      <div className="border-t border-line">
        <div
          className={cn(
            pageFrameClass,
            "flex flex-col gap-1 py-3 text-xs leading-5 text-text-dim sm:flex-row sm:items-center sm:justify-between",
            "pb-[calc(0.75rem+3.5rem+env(safe-area-inset-bottom))] md:pb-3"
          )}
        >
          <p>{t("footer.noProfit")}</p>
          <p className="shrink-0">
            © {year} {t("brand.name")}
          </p>
        </div>
      </div>
    </footer>
  );
}
