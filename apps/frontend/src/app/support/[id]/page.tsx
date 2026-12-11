"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { useParams } from "next/navigation";
import { infoCopy } from "@/lib/info-copy";
import { formatWhenTime } from "@/lib/money";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

function token(): string | null {
  if (typeof window === "undefined") return null;
  const raw = sessionStorage.getItem("exchange.session");
  if (!raw) return null;
  try {
    return JSON.parse(raw).token as string;
  } catch {
    return null;
  }
}

export default function ComplaintPage() {
  const params = useParams<{ id: string }>();
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).support;
  const [row, setRow] = useState<Record<string, unknown> | null>(null);
  const [missing, setMissing] = useState(false);

  useEffect(() => {
    const bearer = token();
    if (!bearer) {
      setMissing(true);
      return;
    }
    publicGet(`/api/complaints/${params.id}`, bearer).then(async (response) => {
      if (!response.ok) {
        setMissing(true);
        return;
      }
      setRow(await response.json());
    });
  }, [params.id]);

  if (missing) {
    return (
      <main className="mx-auto max-w-3xl px-4 py-8">
        <Back label={copy.back} />
        <p className="mt-4 text-sm text-text">{copy.missing}</p>
      </main>
    );
  }
  if (!row) return <main className="mx-auto max-w-3xl px-4 py-8 text-sm text-text-dim">{copy.loading}</main>;

  const state = String(row.state ?? "");
  const due = formatWhenTime(typeof row.due_at === "string" ? row.due_at : null);

  return (
    <main className="mx-auto max-w-3xl px-4 py-8 md:py-10">
      <Back label={copy.back} />
      <p className="mt-4 font-mono text-xs text-text-dim">{String(row.code ?? "")}</p>
      <h1 className="mt-1 text-xl text-text">{String(row.subject ?? row.code ?? "")}</h1>
      <dl className="mt-4 space-y-1 text-sm text-text-dim">
        <div>
          {copy.states[state] ?? state}
        </div>
        {due && (
          <div>
            {copy.due}: {due}
          </div>
        )}
      </dl>
      {row.result != null && (
        <p className="mt-4 text-sm text-text">
          {copy.result}: {String(row.result)}
        </p>
      )}
      <article className="mt-6 max-w-2xl whitespace-pre-wrap rounded-lg border border-line bg-surface p-4 text-sm leading-7 text-text">
        {String(row.body ?? "")}
      </article>
    </main>
  );
}

function Back({ label }: { label: string }) {
  return (
    <Link href="/support" className="text-sm text-text-dim hover:text-text">
      {label}
    </Link>
  );
}
