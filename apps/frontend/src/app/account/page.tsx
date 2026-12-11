"use client";

import { useLayoutEffect, useState } from "react";
import { Gauge, KeyRound, UserRound } from "lucide-react";
import { AccountView } from "@/components/account/AccountView";
import { ApiKeysPanel } from "@/components/account/ApiKeysPanel";
import { RiskLimitsPanel } from "@/components/account/RiskLimitsPanel";
import { PageFrame } from "@/components/shell/PageFrame";
import { useT, type I18nKey } from "@/lib/i18n";
import { cn } from "@/lib/utils";

const SECTIONS: { id: "profile" | "limits" | "api-keys"; labelKey: I18nKey; icon: typeof UserRound }[] = [
  { id: "profile", labelKey: "account.profile", icon: UserRound },
  { id: "limits", labelKey: "account.limits", icon: Gauge },
  { id: "api-keys", labelKey: "account.apiKeys", icon: KeyRound },
];

type SectionId = (typeof SECTIONS)[number]["id"];

function sectionFromLocation(): SectionId {
  if (typeof window === "undefined") return "profile";
  if (window.location.hash === "#api-keys") return "api-keys";
  if (window.location.hash === "#limits") return "limits";
  return "profile";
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
    const hash = id === "profile" ? "" : `#${id}`;
    const next = `${window.location.pathname}${window.location.search}${hash}`;
    window.history.replaceState(null, "", next);
  };

  return (
    <PageFrame icon={<UserRound />} title={t("account.title")}>
      <div className="grid items-start gap-6 md:grid-cols-[15rem_minmax(0,1fr)] md:gap-10">
        <nav aria-label={t("account.title")} className="md:sticky md:top-16">
          <ul className="space-y-0.5">
            {SECTIONS.map((item) => {
              const Icon = item.icon;
              const active = section === item.id;
              return (
                <li key={item.id}>
                  <button
                    type="button"
                    className={cn(
                      "flex w-full items-center gap-2 rounded-md border-l-2 px-3 py-2 text-left text-sm",
                      active ? "border-brand bg-surface-2 text-text" : "border-transparent text-text-dim hover:text-text"
                    )}
                    aria-current={active ? "page" : undefined}
                    onClick={() => select(item.id)}
                  >
                    <Icon className="h-3.5 w-3.5 shrink-0" />
                    {t(item.labelKey)}
                  </button>
                </li>
              );
            })}
          </ul>
        </nav>
        <div className="min-w-0">
          {section === "profile" ? <AccountView /> : section === "limits" ? <RiskLimitsPanel /> : <ApiKeysPanel />}
        </div>
      </div>
    </PageFrame>
  );
}
