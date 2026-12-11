"use client";

import Link from "next/link";
import { useT } from "@/lib/i18n";
import { BrandMark } from "./BrandMark";

type FooterLink = { href: string; label: string; hint?: string };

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
      ],
    },
    {
      title: t("footer.col.info"),
      links: [
        { href: "/fees", label: t("nav.fees"), hint: t("footer.feesHint") },
        { href: "/disclosures", label: t("nav.disclosures"), hint: t("footer.disclosuresHint") },
        { href: "/procedures", label: t("nav.procedures"), hint: t("footer.proceduresHint") },
        { href: "/learn", label: t("nav.learn"), hint: t("footer.learnHint") },
      ],
    },
    {
      title: t("footer.col.help"),
      links: [
        { href: "/support", label: t("nav.support"), hint: t("footer.supportHint") },
        { href: "/developers", label: t("nav.api"), hint: t("footer.apiHint") },
      ],
    },
  ];

  return (
    <footer className="mt-auto border-t border-line bg-surface">
      <div className="mx-auto w-full max-w-6xl px-4 py-10">
        <div className="grid gap-10 md:grid-cols-12">
          <div className="md:col-span-4">
            <BrandMark wordmark={t("brand.name")} />
            <p className="mt-3 max-w-xs text-sm leading-6 text-text-dim">{t("home.tagline")}</p>
          </div>
          <nav aria-label="Footer" className="grid gap-8 sm:grid-cols-3 md:col-span-8">
            {columns.map((column) => (
              <div key={column.title}>
                <h2 className="text-sm text-text">{column.title}</h2>
                <ul className="mt-3 space-y-3">
                  {column.links.map((link) => (
                    <li key={link.href}>
                      <Link href={link.href} className="group block">
                        <span className="text-sm text-text transition-colors duration-150 group-hover:text-brand">{link.label}</span>
                        {link.hint ? <span className="mt-0.5 block text-xs leading-5 text-text-dim">{link.hint}</span> : null}
                      </Link>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
          </nav>
        </div>
        <p className="mt-10 rounded-lg bg-canvas px-4 py-3 text-sm leading-6 text-text-dim">{t("footer.noProfit")}</p>
      </div>
      <div className="border-t border-line">
        <p className="mx-auto w-full max-w-6xl px-4 py-4 pb-[calc(1rem+56px+env(safe-area-inset-bottom))] text-xs text-text-dim md:pb-4">
          © {year} {t("brand.name")}
        </p>
      </div>
    </footer>
  );
}
