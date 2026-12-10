"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { publicGet } from "@/lib/public";

const LABELS: Record<string, string> = {
  issuance: "Phát hành",
  custody: "Lưu ký",
  trading: "Giao dịch và thanh toán",
  disclosure: "Công bố",
  complaints: "Khiếu nại",
};

export default function ProceduresPage() {
  const [codes, setCodes] = useState<string[]>([]);
  useEffect(() => {
    publicGet("/api/procedures")
      .then((response) => response.json())
      .then((body) => setCodes((body.procedures ?? []).map((row: { code: string }) => row.code)))
      .catch(() => setCodes([]));
  }, []);
  return (
    <main className="mx-auto max-w-3xl px-4 py-6">
      <h1 className="mb-4 text-xl">Quy trình</h1>
      <ul className="space-y-2">
        {codes.map((code) => (
          <li key={code}>
            <Link href={`/procedures/${code}`} className="hover:text-brand">
              {LABELS[code] ?? code}
            </Link>
          </li>
        ))}
      </ul>
    </main>
  );
}
