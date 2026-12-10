"use client";

import { FileBarChart } from "lucide-react";
import { Shell } from "@/components/Shell";
import { PageHeader, Panel } from "@/components/ui";
import { useI18n } from "@/lib/i18n";

export default function ReportsPage() {
  const { t } = useI18n();
  return (
    <Shell role="legal">
      <PageHeader title={t("nav.reports")} />
      <Panel className="max-w-xl p-4">
        <FileBarChart className="mb-3 h-5 w-5 text-brand" />
        <p className="text-sm text-text-dim">{t("reports.body")}</p>
      </Panel>
    </Shell>
  );
}
