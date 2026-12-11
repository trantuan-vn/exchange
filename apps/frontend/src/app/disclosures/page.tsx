"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { Megaphone } from "lucide-react";
import { InfoPage } from "@/components/shell/InfoPage";
import { infoCopy, kindLabel } from "@/lib/info-copy";
import { formatWhen } from "@/lib/money";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

type Item = { id: string; kind: string; title: string | null; published_at: string | null };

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
      icon={<Megaphone className="h-5 w-5 text-brand" />}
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
      <ul className="mt-3 grid gap-3 sm:grid-cols-2">
        {copy.kinds.map((kind) => (
          <li key={kind.kind} className="rounded-lg border border-line bg-surface p-4">
            <h3 className="text-sm text-text">{kind.title}</h3>
            <p className="mt-2 text-sm leading-6 text-text-dim">{kind.body}</p>
          </li>
        ))}
      </ul>

      <section className="mt-8">
        <h2 className="text-sm text-text">{copy.published}</h2>
        {rows.length === 0 ? (
          <p className="mt-3 rounded-lg border border-line bg-surface px-4 py-6 text-sm text-text-dim">{copy.empty}</p>
        ) : (
          <ul className="mt-3 space-y-2">
            {rows.map((row) => (
              <li key={row.id}>
                <Link href={`/disclosures/${row.id}`} className="block rounded-lg border border-line bg-surface px-4 py-3 hover:border-brand/40">
                  <span className="text-xs text-text-dim">
                    {formatWhen(row.published_at) ?? "—"} · {kindLabel(locale, row.kind)}
                  </span>
                  <span className="mt-1 block text-sm text-text">{row.title || kindLabel(locale, row.kind)}</span>
                </Link>
              </li>
            ))}
          </ul>
        )}
      </section>
    </InfoPage>
  );
}
