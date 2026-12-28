"use client";

import { useState } from "react";
import { Button, fieldClass } from "@/components/ui";
import { opsJson } from "@/lib/ops";
import { useI18n, type Key } from "@/lib/i18n";

const OUTCOMES = ["clear", "hit_pep", "inconclusive", "hit_sanctions"] as const;

export function ScreeningForm({
  accountId,
  onRecorded,
}: {
  accountId: string;
  onRecorded: () => void | Promise<void>;
}) {
  const { t } = useI18n();
  const [outcome, setOutcome] = useState<(typeof OUTCOMES)[number]>("clear");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function record() {
    setBusy(true);
    setError(null);
    const { ok, body } = await opsJson<{ code?: string }>("/ops/kyc/screen", {
      method: "POST",
      body: JSON.stringify({ account_id: accountId, outcome }),
    });
    setBusy(false);
    if (!ok) {
      setError(body.code || t("kyc.screenFailed"));
      return;
    }
    await onRecorded();
  }

  return (
    <div className="space-y-2 rounded-md border border-line bg-canvas p-3">
      <p className="text-sm text-text">{t("kyc.screenLead")}</p>
      <label className="block text-xs text-text-dim">
        {t("kyc.col.screen")}
        <select
          className={`${fieldClass} mt-1`}
          value={outcome}
          onChange={(event) => setOutcome(event.target.value as (typeof OUTCOMES)[number])}
        >
          {OUTCOMES.map((item) => (
            <option key={item} value={item}>
              {t(`status.${item}` as Key)}
            </option>
          ))}
        </select>
      </label>
      <Button type="button" disabled={busy} onClick={() => void record()}>
        {busy ? t("kyc.screening") : t("kyc.screenSave")}
      </Button>
      {error ? <p className="text-sm text-danger">{error}</p> : null}
    </div>
  );
}
