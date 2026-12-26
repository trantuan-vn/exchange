"use client";

import Link from "next/link";
import { useParams } from "next/navigation";
import { useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { PageHeader, Panel, StatusBadge } from "@/components/ui";
import { hasRole, loadStaff, opsJson } from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

export default function AccountPage() {
  const { t, locale } = useI18n();
  const params = useParams<{ id: string }>();
  const staff = typeof window === "undefined" ? null : loadStaff();
  const allowed = hasRole(staff, "kyc") || hasRole(staff, "compliance") || hasRole(staff, "withdrawals");
  const [body, setBody] = useState<Record<string, unknown> | null>(null);
  const [denied, setDenied] = useState(false);

  useEffect(() => {
    if (!allowed) {
      setDenied(true);
      return;
    }
    void opsJson<Record<string, unknown>>(`/ops/accounts/${params.id}`).then(({ ok, body: next }) => {
      if (!ok) setDenied(true);
      else setBody(next);
    });
  }, [allowed, params.id]);

  return (
    <Shell roles={["kyc", "compliance", "withdrawals"]}>
      <PageHeader title={shortId(params.id)} />
      <p className="mb-3 text-sm">
        <Link href="/" className="text-brand">
          {t("account.back")}
        </Link>
      </p>
      {denied || !allowed ? (
        <p>{t("account.denied")}</p>
      ) : (
        <Panel className="space-y-2 p-4 text-sm">
          <p>
            {t("kyc.status")} <StatusBadge code={String(body?.status ?? "")} empty="kyc.party.unknown" />
          </p>
          {typeof body?.party_kind === "string" && (
            <p>
              {t("kyc.party")} <StatusBadge code={body.party_kind} empty="kyc.party.unknown" />
            </p>
          )}
          {typeof body?.screening === "string" && (
            <p>
              {t("kyc.col.screen")} <StatusBadge code={body.screening} empty="kyc.screen.none" />
            </p>
          )}
          {typeof body?.close_only === "boolean" && (
            <p>
              {t("alerts.closeOnly")} {body.close_only ? t("params.on") : t("params.off")}
            </p>
          )}
          {Array.isArray(body?.alerts) && (
            <ul className="text-text-dim">
              {(body.alerts as Array<{ id: string; rule: string; created_at: string }>).map((row) => (
                <li key={row.id}>
                  {row.rule} {formatWhen(row.created_at, locale)}
                </li>
              ))}
            </ul>
          )}
        </Panel>
      )}
    </Shell>
  );
}
