"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { PageHeader, Panel } from "@/components/ui";
import { useI18n } from "@/lib/i18n";
import { loadStaff, opsFetch } from "@/lib/ops";

export default function ForeignPage() {
  const { t } = useI18n();
  const [venue, setVenue] = useState("");
  useEffect(() => {
    setVenue(loadStaff()?.venue_id ?? "");
  }, []);
  const vietnam = venue === "vn" || venue === "internal" || venue === "";
  const [actor, setActor] = useState("");
  const [note, setNote] = useState("");

  const post = async (path: string, body: Record<string, unknown>) => {
    const response = await opsFetch(path, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    setNote(response.ok ? "ok" : String(response.status));
  };

  return (
    <Shell>
      <PageHeader title={t("nav.foreign")} />
      <Panel className="max-w-xl space-y-4 p-4">
        {vietnam ? (
          <p className="text-sm text-text">{t("foreign.vn")}</p>
        ) : (
          <>
            <p className="text-sm text-text-dim">{t("foreign.lead")}</p>
            <label className="block text-xs text-text-dim">
              actor_b
              <input
                className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 font-mono text-sm"
                value={actor}
                onChange={(event) => setActor(event.target.value)}
              />
            </label>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                className="h-9 rounded-md bg-surface-2 px-3 text-sm"
                onClick={() =>
                  void post("/ops/venue/seal", {
                    actor_b: actor,
                    quote_ticker: "USDC",
                    quote_kind: "crypto",
                    quote_decimals: 6,
                    data_region: "fixture-intl",
                    retention_years: 7,
                  })
                }
              >
                {t("foreign.seal")}
              </button>
              <button
                type="button"
                className="h-9 rounded-md bg-surface-2 px-3 text-sm"
                onClick={() => void post("/ops/foreign/arm", { actor_b: actor })}
              >
                {t("foreign.arm")}
              </button>
              <button
                type="button"
                className="h-9 rounded-md bg-surface-2 px-3 text-sm"
                onClick={() =>
                  void post("/ops/liquidity/permits", {
                    actor_b: actor,
                    mode: "house_only",
                    license_clause_ref: "house-open",
                    effective_at: new Date().toISOString(),
                  })
                }
              >
                {t("foreign.permit")}
              </button>
            </div>
            {note ? <p className="text-sm text-text-dim">{note}</p> : null}
          </>
        )}
      </Panel>
    </Shell>
  );
}
