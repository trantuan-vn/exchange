"use client";

import { useEffect, useState } from "react";
import { useParams } from "next/navigation";
import { publicGet } from "@/lib/public";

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
  if (missing) return <main className="mx-auto max-w-3xl px-4 py-6">Không tìm thấy vụ này</main>;
  if (!row) return <main className="mx-auto max-w-3xl px-4 py-6 text-text-dim">Đang tải</main>;
  return (
    <main className="mx-auto max-w-3xl px-4 py-6">
      <h1 className="text-xl">{String(row.code ?? "")}</h1>
      <p className="mt-2 text-sm text-text-dim">Trạng thái: {String(row.state ?? "")}</p>
      <p className="text-sm text-text-dim">Hạn: {String(row.due_at ?? "")}</p>
      {row.result != null && <p className="mt-3 text-sm">Kết quả: {String(row.result)}</p>}
      <article className="mt-4 whitespace-pre-wrap text-sm">{String(row.body ?? "")}</article>
    </main>
  );
}
