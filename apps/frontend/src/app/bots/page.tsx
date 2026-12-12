"use client";

import Link from "next/link";
import { Bot } from "lucide-react";
import { BotList } from "@/components/bots/BotList";
import { PageFrame } from "@/components/shell/PageFrame";
import { useT } from "@/lib/i18n";

export default function BotsPage() {
  const t = useT();
  return (
    <PageFrame
      icon={<Bot />}
      title={t("bots.title")}
      lead={t("bots.lead")}
      actions={
        <Link
          href="/bots/new"
          className="inline-flex h-9 items-center rounded-md bg-brand px-3 text-sm font-medium text-primary-foreground"
        >
          {t("bots.new")}
        </Link>
      }
    >
      <BotList />
    </PageFrame>
  );
}
