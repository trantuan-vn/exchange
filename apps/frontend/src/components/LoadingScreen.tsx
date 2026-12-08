"use client";

import { BrandMark } from "@/components/shell/BrandMark";

export function LoadingScreen({ isLoading }: { isLoading: boolean }) {
  if (!isLoading) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-canvas">
      <BrandMark href={null} wordmark="Sàn giao dịch" className="scale-110" />
    </div>
  );
}
