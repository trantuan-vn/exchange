"use client";

import { UserRound } from "lucide-react";
import { AccountView } from "@/components/account/AccountView";
import { useT } from "@/lib/i18n";

export default function AccountPage() {
  const t = useT();
  return (
    <main className="mx-auto max-w-xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="mb-4 inline-flex items-center gap-2 text-xl text-text">
        <UserRound className="h-5 w-5 text-brand" />
        {t("account.title")}
      </h1>
      <AccountView />
    </main>
  );
}
