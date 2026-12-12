"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { Megaphone } from "lucide-react";
import { InfoPage } from "@/components/shell/InfoPage";
import { infoCopy, kindLabel } from "@/lib/info-copy";
import { formatWhen } from "@/lib/money";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

type Item = {
  id: string;
  kind: string;
  title: string | null;
  published_at: string | null;
  drill?: boolean;
};

export default function DisclosuresPage() {
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).disclosures;
  const [rows, setRows] = useState<Item[]>([]);

  useEffect(() => {
    publicGet("/api/disclosures")
      .then((response) => response.json())
      .then((body) => setRows(body.disclosures ?? []))
      .catch(() => setRows([]));
  }, []);

  return (
    <InfoPage
      icon={<Megaphone />}
      title={copy.title}
      lead={
        <>
          {copy.lead}{" "}
          <Link href="/fees" className="text-brand hover:underline">
            {copy.feesLink}
          </Link>
        </>
      }
    >
      <h2 className="text-sm text-text">{copy.kindsTitle}</h2>
      <ul className="mt-3 grid gap-3 sm:grid-cols-2 md:grid-cols-3 xl:grid-cols-5">
        {copy.kinds.map((kind) => (
          <li key={kind.kind} className="rounded-lg border border-line bg-surface p-4">
            <h3 className="text-sm font-medium text-text">{kind.title}</h3>
            <p className="mt-2 text-sm leading-6 text-text-dim">{kind.body}</p>
          </li>
        ))}
      </ul>

      <section className="mt-8">
        <h2 className="text-sm text-text">{copy.drill}</h2>
        <DisclosureList rows={rows.filter((row) => row.drill)} locale={locale} empty={copy.empty} />
      </section>

      <section className="mt-8">
        <h2 className="text-sm text-text">{copy.published}</h2>
        <DisclosureList rows={rows.filter((row) => !row.drill)} locale={locale} empty={copy.empty} />
      </section>
    </InfoPage>
  );
}

function DisclosureList({
  rows,
  locale,
  empty,
}: {
  rows: Item[];
  locale: "vi" | "en";
  empty: string;
}) {
  if (rows.length === 0) {
    return <p className="mt-3 rounded-lg border border-line bg-surface px-4 py-8 text-sm text-text-dim">{empty}</p>;
  }
  return (
    <ul className="mt-3 overflow-hidden rounded-lg border border-line bg-surface">
      {rows.map((row) => (
        <li key={row.id} className="border-b border-line last:border-b-0">
          <Link
            href={`/disclosures/${row.id}`}
            className="grid gap-1 px-4 py-3 transition-colors duration-150 hover:bg-surface-2 md:grid-cols-[11rem_8rem_minmax(0,1fr)] md:items-center md:gap-4"
          >
            <span className="text-xs text-text-dim">{formatWhen(row.published_at) ?? "—"}</span>
            <span className="text-xs text-text-dim">{kindLabel(locale, row.kind)}</span>
            <span className="text-sm text-text">{row.title || kindLabel(locale, row.kind)}</span>
          </Link>
        </li>
      ))}
    </ul>
  );
}
