"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { infoCopy, kindLabel } from "@/lib/info-copy";
import { formatWhenTime } from "@/lib/money";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

export default function DisclosurePage() {
  const params = useParams<{ id: string }>();
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).disclosures;
  const [body, setBody] = useState<Record<string, unknown> | null>(null);
  const [missing, setMissing] = useState(false);

  useEffect(() => {
    publicGet(`/api/disclosures/${params.id}`)
      .then(async (response) => {
        if (!response.ok) {
          setMissing(true);
          return;
        }
        setBody(await response.json());
      })
      .catch(() => setMissing(true));
  }, [params.id]);

  if (missing) {
    return (
      <main className="mx-auto max-w-3xl px-4 py-8">
        <Back href="/disclosures" label={copy.back} />
        <p className="mt-4 text-sm text-text">{copy.missing}</p>
      </main>
    );
  }
  if (!body) {
    return <main className="mx-auto max-w-3xl px-4 py-8 text-sm text-text-dim">{copy.loading}</main>;
  }

  const timeline = Array.isArray(body.timeline) ? body.timeline : [];
  const kind = String(body.kind ?? "");

  return (
    <main className="mx-auto max-w-3xl px-4 py-8 md:py-10">
      <Back href="/disclosures" label={copy.back} />
      <p className="mt-4 text-xs text-text-dim">{kindLabel(locale, kind)}</p>
      <h1 className="mt-1 text-xl text-text">{String(body.title ?? kindLabel(locale, kind))}</h1>
      <article className="mt-6 max-w-2xl whitespace-pre-wrap text-sm leading-7 text-text">
        {String(body.body ?? "")}
      </article>
      {timeline.length > 0 && (
        <ol className="mt-8 space-y-2 border-t border-line pt-4 text-sm text-text-dim">
          {timeline.map((event, index) => {
            const row = event as { kind?: string; at?: string };
            return (
              <li key={index}>
                {String(row.kind ?? "")} · {formatWhenTime(row.at) ?? String(row.at ?? "")}
              </li>
            );
          })}
        </ol>
      )}
    </main>
  );
}

function Back({ href, label }: { href: string; label: string }) {
  return (
    <Link href={href} className="text-sm text-text-dim hover:text-text">
      {label}
    </Link>
  );
}
