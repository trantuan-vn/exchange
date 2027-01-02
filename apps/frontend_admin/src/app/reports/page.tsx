"use client";

import { useState } from "react";
import { Shell } from "@/components/Shell";
import { TabBar, Toast } from "@/components/desk";
import { Button, PageHeader, Panel, fieldClass } from "@/components/ui";
import { opsJson } from "@/lib/ops";
import { useI18n } from "@/lib/i18n";

export default function ReportsPage() {
  const { t } = useI18n();
  const [month, setMonth] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [out, setOut] = useState("");
  const [assessment, setAssessment] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [tab, setTab] = useState("monthly");

  async function monthly() {
    const { ok } = await opsJson("/ops/reports/monthly", {
      method: "POST",
      body: JSON.stringify({ month, out }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
  }

  async function retention() {
    const { ok } = await opsJson("/ops/exports/retention", {
      method: "POST",
      body: JSON.stringify({ from, to, out }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
  }

  async function pack() {
    const { ok, body } = await opsJson<{ assessment_ref?: string | null }>("/ops/exports/licensing", {
      method: "POST",
      body: JSON.stringify({ out }),
    });
    if (ok) {
      const ref = body.assessment_ref;
      setAssessment(ref && String(ref).trim() ? String(ref) : "");
    }
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
  }

  return (
    <Shell role="legal">
      <PageHeader title={t("nav.reports")} hint={t("reports.body")} />
      <TabBar
        tabs={[
          { id: "monthly", label: t("desk.monthly") },
          { id: "retention", label: t("desk.retention") },
          { id: "pack", label: t("desk.pack") },
        ]}
        value={tab}
        onChange={setTab}
      />
      <Panel className="max-w-xl space-y-3 p-4">
        <p className="text-sm text-text-dim">{t("reports.out")}</p>
        <input
          className={fieldClass}
          value={out}
          onChange={(event) => setOut(event.target.value)}
          placeholder="/var/tmp/exchange-reports"
        />
        {tab === "monthly" && (
          <>
            <input
              className={fieldClass}
              value={month}
              onChange={(event) => setMonth(event.target.value)}
              placeholder="2026-12"
            />
            <Button type="button" onClick={() => void monthly()}>
              {t("reports.month")}
            </Button>
          </>
        )}
        {tab === "retention" && (
          <>
            <input
              className={fieldClass}
              value={from}
              onChange={(event) => setFrom(event.target.value)}
              placeholder={t("list.from")}
            />
            <input
              className={fieldClass}
              value={to}
              onChange={(event) => setTo(event.target.value)}
              placeholder={t("list.to")}
            />
            <Button type="button" onClick={() => void retention()}>
              {t("reports.retention")}
            </Button>
          </>
        )}
        {tab === "pack" && (
          <>
            <Button type="button" onClick={() => void pack()}>
              {t("reports.pack")}
            </Button>
            {(assessment === null || assessment === "") && <p className="text-sm">{t("reports.unassessed")}</p>}
          </>
        )}
        <Toast text={message} />
      </Panel>
    </Shell>
  );
}
