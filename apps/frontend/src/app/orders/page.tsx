"use client";

import { Receipt } from "lucide-react";
import { BottomPanel } from "@/components/bottom-panel";
import { useT } from "@/lib/i18n";

export default function OrdersPage() {
  const t = useT();
  return (
    <main className="mx-auto max-w-6xl px-4 py-6 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-8">
      <h1 className="mb-4 inline-flex items-center gap-2 text-xl text-text">
        <Receipt className="h-5 w-5 text-brand" />
        {t("orders.title")}
      </h1>
      <div className="h-[640px] overflow-hidden rounded-lg border border-line bg-surface">
        <BottomPanel />
      </div>
    </main>
  );
}
