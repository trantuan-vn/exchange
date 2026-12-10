"use client";

import { useEffect, useState } from "react";
import { useParams } from "next/navigation";
import { publicGet } from "@/lib/public";

export default function DisclosurePage() {
  const params = useParams<{ id: string }>();
  const [body, setBody] = useState<Record<string, unknown> | null>(null);
  const [missing, setMissing] = useState(false);
  useEffect(() => {
    publicGet(`/api/disclosures/${params.id}`).then(async (response) => {
      if (!response.ok) {
        setMissing(true);
        return;
      }
      setBody(await response.json());
    });
  }, [params.id]);
  if (missing) return <main className="mx-auto max-w-3xl px-4 py-6">Không tìm thấy bản này.</main>;
  if (!body) return <main className="mx-auto max-w-3xl px-4 py-6 text-text-dim">Đang tải</main>;
  const timeline = Array.isArray(body.timeline) ? body.timeline : [];
  return (
    <main className="mx-auto max-w-3xl px-4 py-6">
      <p className="text-xs text-text-dim">{String(body.kind ?? "")}</p>
      <h1 className="mt-1 text-xl">{String(body.title ?? "")}</h1>
      <article className="mt-4 whitespace-pre-wrap text-sm">{String(body.body ?? "")}</article>
      {timeline.length > 0 && (
        <ol className="mt-6 space-y-2 text-sm text-text-dim">
          {timeline.map((event, index) => (
            <li key={index}>
              {String((event as { kind?: string }).kind)} · {String((event as { at?: string }).at)}
            </li>
          ))}
        </ol>
      )}
    </main>
  );
}
