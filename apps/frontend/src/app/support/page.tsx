"use client";

import { FormEvent, useEffect, useState } from "react";
import Link from "next/link";
import { LifeBuoy } from "lucide-react";
import { InfoPage } from "@/components/shell/InfoPage";
import { infoCopy } from "@/lib/info-copy";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

type Complaint = { id: string; code: string; subject: string; state?: string };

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

export default function SupportPage() {
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).support;
  const [subject, setSubject] = useState("");
  const [body, setBody] = useState("");
  const [code, setCode] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rows, setRows] = useState<Complaint[]>([]);
  const [authed, setAuthed] = useState<boolean | null>(null);

  useEffect(() => {
    const bearer = token();
    setAuthed(Boolean(bearer));
    if (!bearer) {
      setRows([]);
      return;
    }
    publicGet("/api/complaints", bearer)
      .then((response) => (response.ok ? response.json() : { complaints: [] }))
      .then((payload) => setRows(payload.complaints ?? []))
      .catch(() => setRows([]));
  }, [code]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    const bearer = token();
    if (!bearer) {
      setError(copy.login);
      return;
    }
    const response = await fetch(`${(await import("@/lib/api")).getApiUrl()}/api/complaints`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${bearer}` },
      body: JSON.stringify({ subject, body }),
    });
    const payload = await response.json().catch(() => ({}));
    if (!response.ok) {
      setError(copy.fail);
      return;
    }
    setCode(payload.code);
    setSubject("");
    setBody("");
  }

  return (
    <InfoPage icon={<LifeBuoy className="h-5 w-5 text-brand" />} title={copy.title} lead={copy.lead}>
      <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_17rem]">
        <form onSubmit={submit} className="space-y-3 rounded-lg border border-line bg-surface p-4">
          <label className="block">
            <span className="text-xs text-text-dim">{copy.subject}</span>
            <input
              value={subject}
              onChange={(event) => setSubject(event.target.value)}
              maxLength={120}
              required
              className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-3 text-sm text-text outline-none"
            />
          </label>
          <label className="block">
            <span className="text-xs text-text-dim">{copy.body}</span>
            <textarea
              value={body}
              onChange={(event) => setBody(event.target.value)}
              maxLength={4000}
              required
              className="mt-1 h-32 w-full rounded-md border border-line bg-surface-2 px-3 py-2 text-sm text-text outline-none"
            />
          </label>
          <button type="submit" className="inline-flex h-9 items-center rounded-md bg-brand px-4 text-sm font-medium text-primary-foreground">
            {copy.submit}
          </button>
          {code && (
            <p className="text-sm text-text">
              {copy.sent} <span className="font-mono">{code}</span>
            </p>
          )}
          {error && <p className="text-sm text-danger">{error}</p>}
        </form>
        <aside className="rounded-lg border border-line bg-surface p-4 text-sm leading-6 text-text-dim">
          <p>{copy.aside}</p>
          <Link href="/procedures/complaints" className="mt-3 inline-block text-brand hover:underline">
            {copy.process}
          </Link>
        </aside>
      </div>

      <section className="mt-8">
        <h2 className="text-sm text-text">{copy.yours}</h2>
        {authed === false && <p className="mt-3 text-sm text-text-dim">{copy.login}</p>}
        {authed && rows.length === 0 && <p className="mt-3 text-sm text-text-dim">{copy.empty}</p>}
        {rows.length > 0 && (
          <ul className="mt-3 space-y-2">
            {rows.map((row) => (
              <li key={row.id}>
                <Link href={`/support/${row.id}`} className="block rounded-lg border border-line bg-surface px-4 py-3 hover:border-brand/40">
                  <span className="font-mono text-xs text-text-dim">{row.code}</span>
                  <span className="mt-1 block text-sm text-text">{row.subject}</span>
                  {row.state && <span className="mt-1 block text-xs text-text-dim">{copy.states[row.state] ?? row.state}</span>}
                </Link>
              </li>
            ))}
          </ul>
        )}
      </section>
    </InfoPage>
  );
}
