"use client";

import { FormEvent, useEffect, useState } from "react";
import Link from "next/link";
import { publicGet } from "@/lib/public";

type Complaint = { id: string; code: string; subject: string };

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
  const [subject, setSubject] = useState("");
  const [body, setBody] = useState("");
  const [code, setCode] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rows, setRows] = useState<Complaint[]>([]);

  useEffect(() => {
    const bearer = token();
    if (!bearer) return;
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
      setError("Đăng nhập để gửi khiếu nại.");
      return;
    }
    const response = await fetch(`${(await import("@/lib/api")).getApiUrl()}/api/complaints`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${bearer}` },
      body: JSON.stringify({ subject, body }),
    });
    const payload = await response.json().catch(() => ({}));
    if (!response.ok) {
      setError("Không gửi được.");
      return;
    }
    setCode(payload.code);
    setSubject("");
    setBody("");
  }

  return (
    <main className="mx-auto max-w-3xl px-4 py-6">
      <h1 className="mb-4 text-xl">Hỗ trợ</h1>
      <form onSubmit={submit} className="space-y-3">
        <input
          value={subject}
          onChange={(event) => setSubject(event.target.value)}
          maxLength={120}
          required
          placeholder="Chủ đề"
          className="w-full rounded-md border border-line bg-surface px-3 py-2"
        />
        <textarea
          value={body}
          onChange={(event) => setBody(event.target.value)}
          maxLength={4000}
          required
          placeholder="Nội dung"
          className="h-32 w-full rounded-md border border-line bg-surface px-3 py-2"
        />
        <button type="submit" className="rounded-md bg-surface-2 px-4 py-2">
          Gửi
        </button>
      </form>
      {code && <p className="mt-4">Mã vụ: {code}</p>}
      {error && <p className="mt-4 text-danger">{error}</p>}
      <ul className="mt-6 space-y-2">
        {rows.map((row) => (
          <li key={row.id}>
            <Link href={`/support/${row.id}`} className="hover:text-brand">
              {row.code} · {row.subject}
            </Link>
          </li>
        ))}
      </ul>
    </main>
  );
}
