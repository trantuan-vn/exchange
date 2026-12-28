"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { infoCopy, procedureByCode } from "@/lib/info-copy";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

export default function ProcedurePage() {
  const params = useParams<{ code: string }>();
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).procedures;
  const item = procedureByCode(locale, params.code);
  const [body, setBody] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);

  useEffect(() => {
    setBody(null);
    setMissing(false);
    publicGet(`/api/procedures/${params.code}`)
      .then(async (response) => {
        if (!response.ok) {
          setMissing(true);
          return;
        }
        const json = await response.json();
        setBody(json.body ?? "");
      })
      .catch(() => setMissing(true));
  }, [params.code]);

  const others = copy.items.filter((row) => row.code !== params.code);

  if (body === null && !missing) {
    return <main className="mx-auto max-w-3xl px-4 py-8 text-sm text-text-dim">{copy.loading}</main>;
  }
  if (missing && !item) {
    return (
      <main className="mx-auto max-w-3xl px-4 py-8">
        <Back label={copy.back} />
        <p className="mt-4 text-sm text-text">{copy.missing}</p>
      </main>
    );
  }

  const title = item?.title ?? params.code;
  const text = body === null ? (item?.body ?? "") : stripHeading(body);
  const pending = body === null;

  return (
    <main className="mx-auto max-w-3xl px-4 py-8 md:py-10">
      <Back label={copy.back} />
      <p className="mt-4 text-xs text-text-dim">{pending && item ? copy.pending : copy.issued}</p>
      <h1 className="mt-1 text-xl text-text">{title}</h1>
      <article className="mt-6 max-w-2xl space-y-4 text-sm leading-7 text-text">
        {text
          .split(/\n{2,}/)
          .filter(Boolean)
          .map((paragraph) => (
            <p key={paragraph}>{paragraph}</p>
          ))}
      </article>
      {others.length > 0 && (
        <section className="mt-10 border-t border-line pt-6">
          <h2 className="text-sm text-text">{copy.others}</h2>
          <ul className="mt-3 space-y-2">
            {others.map((row) => (
              <li key={row.code}>
                <Link href={`/procedures/${row.code}`} className="text-sm text-text-dim hover:text-brand">
                  {row.title}
                </Link>
              </li>
            ))}
          </ul>
        </section>
      )}
    </main>
  );
}

function stripHeading(body: string): string {
  return body.replace(/^#\s+.+\n+/, "").trim();
}

function Back({ label }: { label: string }) {
  return (
    <Link href="/procedures" className="text-sm text-text-dim hover:text-text">
      {label}
    </Link>
  );
}
