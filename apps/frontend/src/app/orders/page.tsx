"use client";

import { Receipt } from "lucide-react";
import { BottomPanel } from "@/components/bottom-panel";
import { PageFrame } from "@/components/shell/PageFrame";
import { useT } from "@/lib/i18n";

export default function OrdersPage() {
  const t = useT();
  return (
    <PageFrame fill icon={<Receipt />} title={t("orders.title")}>
      <div className="min-h-[28rem] flex-1 overflow-hidden rounded-lg border border-line bg-surface">
        <BottomPanel />
      </div>
    </PageFrame>
  );
}
