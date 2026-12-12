"use client";

import { SlidersHorizontal } from "lucide-react";
import { RiskLimitsPanel } from "@/components/account/RiskLimitsPanel";
import { PageFrame } from "@/components/shell/PageFrame";
import { useT } from "@/lib/i18n";

export default function ParametersPage() {
  const t = useT();
  return (
    <PageFrame icon={<SlidersHorizontal />} title={t("nav.parameters")}>
      <RiskLimitsPanel />
    </PageFrame>
  );
}
