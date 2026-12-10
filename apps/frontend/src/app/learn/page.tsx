"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { publicGet } from "@/lib/public";

type Item = { id: string; kind: string; title: string | null };

export default function LearnPage() {
  const [rows, setRows] = useState<Item[]>([]);
  useEffect(() => {
    publicGet("/api/disclosures")
      .then((response) => response.json())
      .then((body) => setRows((body.disclosures ?? []).filter((row: Item) => row.kind === "knowledge")))
      .catch(() => setRows([]));
  }, []);
  return (
    <main className="mx-auto max-w-3xl px-4 py-6">
      <h1 className="mb-4 text-xl">Kiến thức</h1>
      <ul className="space-y-2">
        {rows.map((row) => (
          <li key={row.id}>
            <Link href={`/disclosures/${row.id}`} className="hover:text-brand">
              {row.title || "Bài viết"}
            </Link>
          </li>
        ))}
      </ul>
    </main>
  );
}
