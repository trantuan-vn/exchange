"use client";

import { Bot } from "lucide-react";
import { NewBotForm } from "@/components/bots/NewBotForm";
import { PageFrame } from "@/components/shell/PageFrame";
import { useT } from "@/lib/i18n";

export default function NewBotPage() {
  const t = useT();
  return (
    <PageFrame icon={<Bot />} title={t("bots.newTitle")} lead={t("bots.newLead")}>
      <NewBotForm />
    </PageFrame>
  );
}
