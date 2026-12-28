"use client";

import { useEffect, useState } from "react";
import Link from "next/link";
import { ScrollText } from "lucide-react";
import { InfoPage } from "@/components/shell/InfoPage";
import { infoCopy } from "@/lib/info-copy";
import { publicGet } from "@/lib/public";
import { useUiStore } from "@/lib/ui-store";

export default function ProceduresPage() {
  const locale = useUiStore((state) => state.locale);
  const copy = infoCopy(locale).procedures;
  const [issued, setIssued] = useState<Set<string>>(new Set());
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");

  useEffect(() => {
    publicGet("/api/procedures")
      .then((response) => response.json())
      .then((body) => {
        setIssued(new Set((body.procedures ?? []).map((row: { code: string }) => row.code)));
        setStatus("ready");
      })
      .catch(() => setStatus("error"));
  }, []);

  return (
    <InfoPage icon={<ScrollText />} title={copy.title} lead={copy.lead}>
      {status === "error" && <p className="mb-3 text-sm text-text">{copy.unread}</p>}
      <ul className="grid gap-3 lg:grid-cols-2">
        {copy.items.map((item) => {
          const badge = status === "ready" ? (issued.has(item.code) ? copy.issued : copy.pending) : null;
          return (
            <li key={item.code}>
              <Link
                href={`/procedures/${item.code}`}
                className="block rounded-lg border border-line bg-surface p-4 hover:border-brand/40"
              >
                <span className="flex items-start justify-between gap-3">
                  <span className="text-sm text-text">{item.title}</span>
                  {badge && <span className="shrink-0 text-xs text-text-dim">{badge}</span>}
                </span>
                <span className="mt-2 block text-sm leading-6 text-text-dim">{item.body}</span>
              </Link>
            </li>
          );
        })}
      </ul>
    </InfoPage>
  );
}
