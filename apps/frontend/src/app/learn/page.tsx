"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { BookOpen } from "lucide-react";
import { InfoPage } from "@/components/shell/InfoPage";
import { infoCopy } from "@/lib/info-copy";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

type Item = { id: string; kind: string; title: string | null };

export default function LearnPage() {
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).learn;
  const [rows, setRows] = useState<Item[]>([]);

  useEffect(() => {
    publicGet("/api/disclosures")
      .then((response) => response.json())
      .then((body) => setRows((body.disclosures ?? []).filter((row: Item) => row.kind === "knowledge")))
      .catch(() => setRows([]));
  }, []);

  return (
    <InfoPage icon={<BookOpen />} title={copy.title} lead={copy.lead}>
      {rows.length > 0 && (
        <section>
          <h2 className="text-sm text-text">{copy.published}</h2>
          <ul className="mt-3 space-y-2">
            {rows.map((row) => (
              <li key={row.id}>
                <Link
                  href={`/disclosures/${row.id}`}
                  className="block rounded-lg border border-line bg-surface px-4 py-3 text-sm text-text hover:border-brand/40"
                >
                  {row.title || copy.title}
                </Link>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section className={rows.length > 0 ? "mt-8" : undefined}>
        <h2 className="text-sm text-text">{copy.basics}</h2>
        <ul className="mt-3 grid gap-3 md:grid-cols-2">
          {copy.items.map((item) => (
            <li key={item.title} className="rounded-lg border border-line bg-surface p-4">
              <h3 className="text-sm text-text">{item.title}</h3>
              <p className="mt-2 text-sm leading-6 text-text-dim">{item.body}</p>
              {item.href && item.link && (
                <Link href={item.href} className="mt-3 inline-block text-sm text-brand hover:underline">
                  {item.link}
                </Link>
              )}
            </li>
          ))}
        </ul>
      </section>
    </InfoPage>
  );
}
