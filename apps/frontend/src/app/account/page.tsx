"use client";

import { useLayoutEffect, useState } from "react";
import { KeyRound, UserRound } from "lucide-react";
import { AccountView } from "@/components/account/AccountView";
import { ApiKeysPanel } from "@/components/account/ApiKeysPanel";
import { useT, type I18nKey } from "@/lib/i18n";
import { cn } from "@/lib/utils";

const SECTIONS: { id: "profile" | "api-keys"; labelKey: I18nKey; icon: typeof UserRound }[] = [
  { id: "profile", labelKey: "account.profile", icon: UserRound },
  { id: "api-keys", labelKey: "account.apiKeys", icon: KeyRound },
];

type SectionId = (typeof SECTIONS)[number]["id"];

function sectionFromLocation(): SectionId {
  if (typeof window === "undefined") return "profile";
  return window.location.hash === "#api-keys" ? "api-keys" : "profile";
}

export default function AccountPage() {
  const t = useT();
  const [section, setSection] = useState<SectionId>("profile");

  useLayoutEffect(() => {
    const sync = () => setSection(sectionFromLocation());
    sync();
    window.addEventListener("hashchange", sync);
    return () => window.removeEventListener("hashchange", sync);
  }, []);

  const select = (id: SectionId) => {
    setSection(id);
    const next =
      id === "api-keys"
        ? `${window.location.pathname}${window.location.search}#api-keys`
        : `${window.location.pathname}${window.location.search}`;
    window.history.replaceState(null, "", next);
  };

  return (
    <main className="mx-auto max-w-3xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="text-xl text-text">{t("account.title")}</h1>
      <div className="mt-4 flex gap-1 overflow-x-auto border-b border-line">
        {SECTIONS.map((item) => {
          const Icon = item.icon;
          const active = section === item.id;
          return (
            <button
              key={item.id}
              type="button"
              className={cn(
                "inline-flex items-center gap-1.5 border-b-2 px-3 py-2 text-sm whitespace-nowrap",
                active ? "border-brand text-text" : "border-transparent text-text-dim"
              )}
              onClick={() => select(item.id)}
            >
              <Icon className="h-3.5 w-3.5" />
              {t(item.labelKey)}
            </button>
          );
        })}
      </div>
      <div className="mt-4">{section === "profile" ? <AccountView /> : <ApiKeysPanel />}</div>
    </main>
  );
}
