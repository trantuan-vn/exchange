"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { publicGet } from "@/lib/public";

type Item = { id: string; kind: string; title: string | null; published_at: string | null };

export default function DisclosuresPage() {
  const [rows, setRows] = useState<Item[]>([]);
  useEffect(() => {
    publicGet("/api/disclosures")
      .then((response) => response.json())
      .then((body) => setRows(body.disclosures ?? []))
      .catch(() => setRows([]));
  }, []);
  return (
    <main className="mx-auto max-w-3xl px-4 py-6">
      <h1 className="mb-4 text-xl">Công bố</h1>
      <ul className="divide-y divide-line">
        {rows.map((row) => (
          <li key={row.id} className="py-3">
            <Link href={`/disclosures/${row.id}`} className="block hover:text-brand">
              <span className="text-xs text-text-dim">{row.published_at?.slice(0, 10)} · {row.kind}</span>
              <span className="mt-1 block">{row.title || row.kind}</span>
            </Link>
          </li>
        ))}
      </ul>
    </main>
  );
}
