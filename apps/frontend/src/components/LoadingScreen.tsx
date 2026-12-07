"use client";

export function LoadingScreen({ isLoading }: { isLoading: boolean }) {
  if (!isLoading) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-canvas">
      <p className="text-sm text-text">Sàn giao dịch</p>
    </div>
  );
}
