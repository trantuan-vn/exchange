"use client";

import { useEffect, useState } from "react";
import { Button, fieldClass } from "@/components/ui";
import { opsJson } from "@/lib/ops";
import { useI18n, type Key } from "@/lib/i18n";

const OUTCOMES = ["clear", "hit_pep", "inconclusive", "hit_sanctions"] as const;

export function AddressScreeningForm({
  tokens,
  token,
  address,
  lockTarget = false,
  onRecorded,
}: {
  tokens: string[];
  token?: string;
  address?: string;
  lockTarget?: boolean;
  onRecorded: () => void | Promise<void>;
}) {
  const { t } = useI18n();
  const [asset, setAsset] = useState(token ?? tokens[0] ?? "");
  const [destination, setDestination] = useState(address ?? "");
  const [outcome, setOutcome] = useState<(typeof OUTCOMES)[number]>("clear");
  const [listName, setListName] = useState("sanctions");
  const [listVersion, setListVersion] = useState("2026-12");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (token) setAsset(token);
  }, [token]);

  useEffect(() => {
    if (address) setDestination(address);
  }, [address]);

  useEffect(() => {
    if (!asset && tokens[0]) setAsset(tokens[0]);
  }, [asset, tokens]);

  async function record() {
    setBusy(true);
    setError(null);
    const { ok, body } = await opsJson<{ code?: string }>("/ops/addresses/screen", {
      method: "POST",
      body: JSON.stringify({
        token: asset,
        address: destination,
        outcome,
        list_name: listName,
        list_version: listVersion,
      }),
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
      <p className="text-sm text-text">{t("wd.screenLead")}</p>
      <div className="grid gap-2 sm:grid-cols-2">
        <label className="block text-xs text-text-dim">
          {t("assets.ticker")}
          {lockTarget ? (
            <p className="mt-1 text-sm text-text">{asset}</p>
          ) : (
            <select className={`${fieldClass} mt-1`} value={asset} onChange={(event) => setAsset(event.target.value)}>
              {tokens.map((item) => (
                <option key={item} value={item}>
                  {item}
                </option>
              ))}
            </select>
          )}
        </label>
        <label className="block text-xs text-text-dim">
          {t("wd.fullDest")}
          <input
            className={`${fieldClass} mt-1 font-mono`}
            value={destination}
            disabled={lockTarget}
            onChange={(event) => setDestination(event.target.value)}
          />
        </label>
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
        <label className="block text-xs text-text-dim">
          {t("wd.screenList")}
          <input
            className={`${fieldClass} mt-1`}
            value={listName}
            onChange={(event) => setListName(event.target.value)}
          />
        </label>
        <label className="block text-xs text-text-dim">
          {t("wd.screenVersion")}
          <input
            className={`${fieldClass} mt-1`}
            value={listVersion}
            onChange={(event) => setListVersion(event.target.value)}
          />
        </label>
      </div>
      <Button type="button" disabled={busy || !asset || !destination.trim()} onClick={() => void record()}>
        {busy ? t("kyc.screening") : t("kyc.screenSave")}
      </Button>
      {error ? <p className="text-sm text-danger">{error}</p> : null}
    </div>
  );
}
