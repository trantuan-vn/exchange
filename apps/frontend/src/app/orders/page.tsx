"use client";

import { BottomPanel } from "@/components/bottom-panel";

export default function OrdersPage() {
  return (
    <main className="mx-auto max-w-6xl px-4 py-6 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-8">
      <h1 className="mb-4 text-xl text-text">Lệnh</h1>
      <div className="h-[640px]">
        <BottomPanel />
      </div>
    </main>
  );
}
