"use client";

import { useEffect, useState } from "react";
import { useParams } from "next/navigation";
import { publicGet } from "@/lib/public";

export default function ProcedurePage() {
  const params = useParams<{ code: string }>();
  const [body, setBody] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);
  useEffect(() => {
    publicGet(`/api/procedures/${params.code}`).then(async (response) => {
      if (!response.ok) {
        setMissing(true);
        return;
      }
      const json = await response.json();
      setBody(json.body ?? "");
    });
  }, [params.code]);
  if (missing) return <main className="mx-auto max-w-3xl px-4 py-6">Không tìm thấy quy trình này.</main>;
  if (body === null) return <main className="mx-auto max-w-3xl px-4 py-6 text-text-dim">Đang tải</main>;
  return (
    <main className="mx-auto max-w-3xl px-4 py-6">
      <article className="whitespace-pre-wrap text-sm">{body}</article>
    </main>
  );
}
