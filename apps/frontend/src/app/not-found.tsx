"use client";

import Link from "next/link";
import { ArrowLeft } from "lucide-react";
import { BrandMark } from "@/components/shell/BrandMark";
import { useT } from "@/lib/i18n";

export default function NotFound() {
  const t = useT();
  return (
    <main className="flex min-h-[50vh] flex-col items-start justify-center gap-4 px-4">
      <BrandMark href={null} wordmark={t("brand.name")} />
      <h1 className="text-xl text-text">{t("notFound.title")}</h1>
      <Link href="/" className="inline-flex items-center gap-2 text-sm text-brand">
        <ArrowLeft className="h-4 w-4" />
        {t("notFound.home")}
      </Link>
    </main>
  );
}
