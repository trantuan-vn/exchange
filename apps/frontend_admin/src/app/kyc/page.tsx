"use client";

import Link from "next/link";
import { useCallback, useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { Drawer, DualBlock, FilterBar, FilterField, MoreButton, Toast } from "@/components/desk";
import { Button, EmptyRow, PageHeader, Panel, StatusBadge, fieldClass, td, th } from "@/components/ui";
import { hasRole, loadStaff, opsJson, queryString, reasonError } from "@/lib/ops";
import { formatWhen, shortId, statusKey } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Row = { account_id: string; party_kind: string | null; submitted_at: string | null; screening: string | null };
type View = {
  account_id: string;
  status: string;
  party_kind: string | null;
  screening: Array<{ outcome: string; list_name?: string }>;
  documents: Array<{ id?: string; content_type?: string; bytes_base64?: string }>;
};

const PAGE = 50;

export default function KycPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const [screening, setScreening] = useState("");
  const [cursor, setCursor] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [view, setView] = useState<View | null>(null);
  const [reason, setReason] = useState("");
  const [actorB, setActorB] = useState("");
  const [needSecond, setNeedSecond] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();
  const allowed = hasRole(staff, "kyc");

  const load = useCallback(
    async (nextCursor?: string | null, append = false) => {
      const { ok, body } = await opsJson<{ queue?: Row[] }>(
        `/ops/kyc/queue${queryString({ screening: screening || undefined, limit: PAGE, cursor: nextCursor || undefined })}`
      );
      const queue = ok ? (body.queue ?? []) : [];
      setRows((current) => (append ? [...current, ...queue] : queue));
      setMore(queue.length === PAGE);
      setCursor(queue.at(-1)?.account_id ?? null);
    },
    [screening]
  );

  useEffect(() => {
    if (!allowed) return;
    void load();
  }, [allowed, load]);

  async function open(accountId: string) {
    const { ok, body } = await opsJson<View>("/ops/kyc/view", {
      method: "POST",
      body: JSON.stringify({ account_id: accountId }),
    });
    if (ok) {
      setView(body);
      setNeedSecond(false);
      setActorB("");
      setMessage(null);
    }
  }

  function closeDrawer() {
    setView(null);
    setNeedSecond(false);
    setActorB("");
    setReason("");
  }

  async function decide(status: string, second?: string) {
    if (!view) return;
    const problem = reasonError(reason);
    if (problem) {
      setMessage(t(problem));
      return;
    }
    const { ok, body } = await opsJson<{ code?: string }>("/ops/kyc/decide", {
      method: "POST",
      body: JSON.stringify({
        account_id: view.account_id,
        status,
        reason,
        actor_b: second || null,
      }),
    });
    if (!ok) {
      if (body.code === "APPROVAL_NEEDS_SECOND") {
        setNeedSecond(true);
        setMessage(t("kyc.needsSecond"));
        return;
      }
      setMessage(
        body.code === "SELF_APPROVAL"
          ? t("kyc.self")
          : body.code === "SCREENING_BLOCKED"
            ? t("kyc.blocked")
            : body.code === "ROLE_FORBIDDEN"
              ? t("kyc.forbidden")
              : t("kyc.forbidden")
      );
      return;
    }
    setMessage(t("action.recorded"));
    closeDrawer();
    await load();
  }

  const outcome = view?.screening?.[0]?.outcome ?? rows.find((row) => row.account_id === view?.account_id)?.screening ?? null;
  const sanctions = outcome === "hit_sanctions";
  const dual = outcome === "hit_pep" || outcome === "inconclusive" || needSecond;

  return (
    <Shell role="kyc">
      <PageHeader title={t("nav.kyc")} />
      <FilterBar>
        <FilterField label={t("kyc.filter.screen")}>
          <select className={fieldClass} value={screening} onChange={(event) => setScreening(event.target.value)}>
            <option value="">{t("list.all")}</option>
            <option value="clear">{t("status.clear")}</option>
            <option value="hit_pep">{t("status.hit_pep")}</option>
            <option value="inconclusive">{t("status.inconclusive")}</option>
            <option value="hit_sanctions">{t("status.hit_sanctions")}</option>
          </select>
        </FilterField>
      </FilterBar>
      <Panel>
        <table className="w-full min-w-[640px] text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("kyc.col.account")}</th>
              <th className={th}>{t("kyc.col.party")}</th>
              <th className={th}>{t("kyc.col.screen")}</th>
              <th className={th}>{t("kyc.col.submitted")}</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 && <EmptyRow colSpan={4}>{t("kyc.empty")}</EmptyRow>}
            {rows.map((row) => (
              <tr
                key={row.account_id}
                className="cursor-pointer border-b border-line last:border-0 hover:bg-surface-2"
                onClick={() => void open(row.account_id)}
              >
                <td className={`${td} num`}>
                  {shortId(row.account_id)}{" "}
                  <Link
                    className="text-brand"
                    href={`/accounts/${row.account_id}?from=/kyc`}
                    onClick={(event) => event.stopPropagation()}
                  >
                    {t("account.open")}
                  </Link>
                </td>
                <td className={td}>
                  {statusKey(row.party_kind) ? <StatusBadge code={row.party_kind} empty="kyc.party.unknown" /> : t("kyc.party.unknown")}
                </td>
                <td className={td}>
                  <StatusBadge code={row.screening} empty="kyc.screen.none" />
                </td>
                <td className={`${td} num text-text-dim`}>{formatWhen(row.submitted_at, locale)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <MoreButton show={more} onClick={() => void load(cursor, true)} />
      <Toast text={message} />
      {view && (
        <Drawer title={shortId(view.account_id)} onClose={closeDrawer}>
          <Dossier view={view} />
          <div className="mt-4 space-y-3">
            {sanctions && <p className="text-sm text-danger">{t("kyc.blocked")}</p>}
            {!sanctions && !dual && (
              <>
                <ReasonBox value={reason} onChange={setReason} />
                <div className="flex flex-wrap gap-2">
                  <Button type="button" disabled={!staff?.may_approve} onClick={() => void decide("approved")}>
                    {t("kyc.approve")}
                  </Button>
                  <Button type="button" variant="danger" disabled={!staff?.may_approve} onClick={() => void decide("rejected")}>
                    {t("kyc.reject")}
                  </Button>
                  <Button type="button" variant="danger" disabled={!staff?.may_approve} onClick={() => void decide("restricted")}>
                    {t("kyc.restrict")}
                  </Button>
                </div>
              </>
            )}
            {!sanctions && dual && (
              <>
                <DualBlock
                  role="kyc"
                  actorB={actorB}
                  onActorB={setActorB}
                  reason={reason}
                  onReason={setReason}
                  needReason
                  onConfirm={() => void decide("approved", actorB)}
                />
                <ReasonBox value={reason} onChange={setReason} />
                <div className="flex flex-wrap gap-2">
                  <Button type="button" variant="danger" disabled={!staff?.may_approve} onClick={() => void decide("rejected")}>
                    {t("kyc.reject")}
                  </Button>
                  <Button type="button" variant="danger" disabled={!staff?.may_approve} onClick={() => void decide("restricted")}>
                    {t("kyc.restrict")}
                  </Button>
                </div>
              </>
            )}
            {sanctions && (
              <>
                <ReasonBox value={reason} onChange={setReason} />
                <div className="flex flex-wrap gap-2">
                  <Button type="button" variant="danger" disabled={!staff?.may_approve} onClick={() => void decide("rejected")}>
                    {t("kyc.reject")}
                  </Button>
                  <Button type="button" variant="danger" disabled={!staff?.may_approve} onClick={() => void decide("restricted")}>
                    {t("kyc.restrict")}
                  </Button>
                </div>
              </>
            )}
          </div>
        </Drawer>
      )}
    </Shell>
  );
}

function Dossier({ view }: { view: View }) {
  const { t, locale } = useI18n();
  const staff = loadStaff();
  const when = new Date().toLocaleString(locale === "en" ? "en-GB" : "vi-VN");
  return (
    <div>
      <p className="text-sm">
        {t("kyc.status")} <StatusBadge code={view.status} empty="kyc.party.unknown" />
      </p>
      <p className="mt-2 text-sm">
        {t("kyc.party")}{" "}
        {statusKey(view.party_kind) ? <StatusBadge code={view.party_kind} empty="kyc.party.unknown" /> : t("kyc.party.unknown")}
      </p>
      <p className="mt-2 text-sm">
        {t("kyc.col.screen")} <StatusBadge code={view.screening?.[0]?.outcome} empty="kyc.screen.none" />
      </p>
      <div className="mt-3 grid gap-3 sm:grid-cols-2">
        {view.documents.map((document) => {
          if (!document.bytes_base64) return null;
          return (
            <div key={document.id} className="relative inline-block overflow-hidden rounded-md border border-line bg-canvas">
              <img alt="" src={`data:${document.content_type};base64,${document.bytes_base64}`} className="max-h-64 w-full object-contain" />
              <span className="pointer-events-none absolute inset-0 flex items-center justify-center">
                <span className="-rotate-12 text-center text-sm font-medium text-warn">
                  {staff?.display_name}
                  <br />
                  {when}
                </span>
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}
