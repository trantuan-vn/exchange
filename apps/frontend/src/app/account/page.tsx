"use client";

import { AccountView } from "@/components/account/AccountView";

export default function AccountPage() {
  return (
    <main className="mx-auto max-w-xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="mb-4 text-xl text-text">Hồ sơ</h1>
      <AccountView />
    </main>
  );
}
