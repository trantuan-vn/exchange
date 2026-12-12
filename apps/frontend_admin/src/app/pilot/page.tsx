"use client";

import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { PageHeader, Panel } from "@/components/ui";
import { useI18n } from "@/lib/i18n";
import { opsFetch } from "@/lib/ops";

type Pilot = {
  missing?: string[];
  pilot_open?: boolean;
  house_enabled?: boolean;
  pool_owed?: { token: string; owed: string }[];
};

export default function PilotPage() {
  const { t } = useI18n();
  const [body, setBody] = useState<Pilot | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    opsFetch("/ops/pilot")
      .then(async (response) => {
        if (!response.ok) {
          setError(String(response.status));
          return;
        }
        setBody(await response.json());
      })
      .catch(() => setError("offline"));
  }, []);

  const missing = body?.missing ?? [];
  const pool = body?.pool_owed ?? [];

  return (
    <Shell>
      <PageHeader title={t("nav.pilot")} />
      <Panel className="max-w-xl p-4">
        <p className="text-sm text-text-dim">{t("pilot.lead")}</p>
        {error ? <p className="mt-3 text-sm text-text">{error}</p> : null}
        {body ? (
          <dl className="mt-4 grid gap-2 text-sm">
            <div className="flex justify-between gap-4">
              <dt className="text-text-dim">pilot_open</dt>
              <dd>{body.pilot_open ? "true" : "false"}</dd>
            </div>
            <div className="flex justify-between gap-4">
              <dt className="text-text-dim">house_enabled</dt>
              <dd>{body.house_enabled ? "true" : "false"}</dd>
            </div>
            <div>
              <dt className="text-text-dim">missing</dt>
              <dd className="mt-1">{missing.length === 0 ? "—" : missing.join(", ")}</dd>
            </div>
            <div>
              <dt className="text-text-dim">pool_owed</dt>
              <dd className="mt-1">
                {pool.length === 0
                  ? "—"
                  : pool.map((row) => `${row.token} ${row.owed}`).join(", ")}
              </dd>
            </div>
          </dl>
        ) : null}
      </Panel>
    </Shell>
  );
}
