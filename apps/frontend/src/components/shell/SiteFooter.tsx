"use client";

import Link from "next/link";
import { useT } from "@/lib/i18n";

export function SiteFooter() {
  const t = useT();
  const links = [
    { href: "/fees", label: t("nav.fees") },
    { href: "/disclosures", label: t("nav.disclosures") },
    { href: "/procedures", label: t("nav.procedures") },
    { href: "/learn", label: t("nav.learn") },
    { href: "/support", label: t("nav.support") },
    { href: "/developers", label: t("nav.api") },
  ];
  return (
    <footer className="mx-auto flex w-full max-w-6xl flex-col gap-2 px-4 py-6 text-xs text-text-dim">
      <nav className="flex flex-wrap gap-x-4 gap-y-1">
        {links.map((link) => (
          <Link key={link.href} href={link.href} className="hover:text-text">
            {link.label}
          </Link>
        ))}
      </nav>
      <p>{t("footer.noProfit")}</p>
    </footer>
  );
}
