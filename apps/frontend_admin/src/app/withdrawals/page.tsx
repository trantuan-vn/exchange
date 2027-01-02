"use client";

import Link from "next/link";
import { useCallback, useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { Drawer, FilterBar, FilterField, MoreButton, Toast } from "@/components/desk";
import { AddressScreeningForm } from "@/components/AddressScreeningForm";
import { Button, EmptyRow, PageHeader, Panel, StatusBadge, fieldClass, td, th } from "@/components/ui";
import { hasRole, loadStaff, opsJson, queryString } from "@/lib/ops";
import { formatWhen, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Row = {
  id: string;
  token: string;
  amount: string;
  destination: string;
  status: string;
  created_at: string;
  approver_a: string | null;
};
type Detail = Row & { account_id: string; approver_b: string | null; address_screening: string | null };
type Screening = {
  id: string;
  token: string;
  address: string;
  outcome: string;
  list_name: string;
  list_version: string;
  at: string;
};

const PAGE = 50;

export default function WithdrawalsPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const [status, setStatus] = useState("awaiting_approval");
  const [search, setSearch] = useState("");
  const [cursor, setCursor] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [detail, setDetail] = useState<Detail | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [tokens, setTokens] = useState<string[]>([]);
  const [screenings, setScreenings] = useState<Screening[]>([]);
  const staff = typeof window === "undefined" ? null : loadStaff();
  const canQueue = hasRole(staff, "withdrawals");

  const load = useCallback(
    async (nextCursor?: string | null, append = false) => {
      if (!canQueue) {
        setRows([]);
        setMore(false);
        return;
      }
      const { ok, body } = await opsJson<{ withdrawals?: Row[] }>(
        `/ops/withdrawals${queryString({ status: status || undefined, limit: PAGE, cursor: nextCursor || undefined })}`
      );
      const list = ok ? (body.withdrawals ?? []) : [];
      setRows((current) => (append ? [...current, ...list] : list));
      setMore(list.length === PAGE);
      setCursor(list.at(-1)?.id ?? null);
    },
    [canQueue, status]
  );

  const loadScreenings = useCallback(async () => {
    const { ok, body } = await opsJson<{ screenings?: Screening[] }>("/ops/addresses/screen?limit=20");
    setScreenings(ok ? (body.screenings ?? []) : []);
  }, []);

  useEffect(() => {
    void load();
    void loadScreenings();
    void opsJson<{ assets?: { ticker: string }[] }>("/ops/assets").then(({ ok, body }) => {
      const next = (ok ? (body.assets ?? []) : []).map((row) => row.ticker).filter((ticker) => ticker !== "VND");
      setTokens(next);
    });
  }, [load, loadScreenings]);

  async function open(id: string) {
    const { ok, body } = await opsJson<Detail>(`/ops/withdrawals/${id}`);
    if (ok) setDetail(body);
  }

  async function approve() {
    if (!detail) return;
    const { ok, body } = await opsJson<{ status?: string; code?: string }>("/ops/withdrawals/approve", {
      method: "POST",
      body: JSON.stringify({ id: detail.id }),
    });
    if (!ok) {
      setMessage(body.code === "SELF_APPROVAL" ? t("kyc.self") : t("kyc.forbidden"));
      return;
    }
    if (body.status === "awaiting_approval") setMessage(t("dual.wait"));
    else setMessage(t("action.recorded"));
    await open(detail.id);
    await load();
    await loadScreenings();
  }

  const visible = rows.filter((row) => !search || row.id.includes(search) || shortId(row.id).includes(search));
  const mine = detail?.approver_a && staff ? detail.approver_a === shortId(staff.staff_id) : false;
  const canApprove = detail?.status === "awaiting_approval" && staff?.may_approve && !mine;

  return (
    <Shell roles={["withdrawals", "compliance"]}>
      <PageHeader title={t("nav.withdrawals")} />
      <Panel className="mb-4 space-y-3 p-4">
        <p className="text-sm font-medium">{t("wd.screen")}</p>
        <AddressScreeningForm
          tokens={tokens}
          onRecorded={async () => {
            setMessage(t("action.recorded"));
            await loadScreenings();
            await load();
            if (detail) await open(detail.id);
          }}
        />
        <p className="text-sm font-medium">{t("wd.screenHistory")}</p>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("assets.ticker")}</th>
              <th className={th}>{t("wd.fullDest")}</th>
              <th className={th}>{t("wd.screen")}</th>
              <th className={th}>{t("wd.col.time")}</th>
            </tr>
          </thead>
          <tbody>
            {screenings.length === 0 && <EmptyRow colSpan={4}>{t("wd.screenEmpty")}</EmptyRow>}
            {screenings.map((row) => (
              <tr key={row.id} className="border-b border-line last:border-0">
                <td className={td}>{row.token}</td>
                <td className={`${td} break-all font-mono text-xs`}>{row.address}</td>
                <td className={td}>
                  <StatusBadge code={row.outcome} empty="kyc.screen.none" />
                </td>
                <td className={`${td} num text-text-dim`}>{formatWhen(row.at, locale)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      {canQueue && (
        <>
          <FilterBar>
            <FilterField label={t("wd.col.status")}>
              <select className={fieldClass} value={status} onChange={(event) => setStatus(event.target.value)}>
                <option value="">{t("list.all")}</option>
                <option value="awaiting_approval">{t("status.awaiting_approval")}</option>
                <option value="requested">{t("status.requested")}</option>
                <option value="approved">{t("status.approved")}</option>
              </select>
            </FilterField>
            <FilterField label={t("list.search")}>
              <input className={fieldClass} value={search} onChange={(event) => setSearch(event.target.value)} />
            </FilterField>
          </FilterBar>
          <Panel>
            <table className="w-full min-w-[760px] text-sm">
              <thead>
                <tr className="border-b border-line">
                  <th className={th}>{t("wd.col.id")}</th>
                  <th className={th}>{t("wd.col.token")}</th>
                  <th className={`${th} text-right`}>{t("wd.col.amount")}</th>
                  <th className={th}>{t("wd.col.dest")}</th>
                  <th className={th}>{t("wd.col.status")}</th>
                  <th className={th}>{t("wd.col.time")}</th>
                  <th className={th}>{t("wd.col.approver")}</th>
                </tr>
              </thead>
              <tbody>
                {visible.length === 0 && <EmptyRow colSpan={7}>{t("wd.empty")}</EmptyRow>}
                {visible.map((row) => (
                  <tr
                    key={row.id}
                    className="cursor-pointer border-b border-line last:border-0 hover:bg-surface-2"
                    onClick={() => void open(row.id)}
                  >
                    <td className={`${td} num`}>{shortId(row.id)}</td>
                    <td className={td}>{row.token}</td>
                    <td className={`${td} num text-right`}>{row.amount}</td>
                    <td className={`${td} num`}>{shortId(row.destination)}</td>
                    <td className={td}>
                      <StatusBadge code={row.status} empty="kyc.party.unknown" />
                    </td>
                    <td className={`${td} num text-text-dim`}>{formatWhen(row.created_at, locale)}</td>
                    <td className={td}>{row.approver_a ? t("wd.yes") : t("wd.no")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </Panel>
          <MoreButton show={more} onClick={() => void load(cursor, true)} />
        </>
      )}
      <Toast text={message} />
      {detail && (
        <Drawer title={t("wd.detail")} onClose={() => setDetail(null)}>
          <dl className="grid gap-2 text-sm">
            <div>
              <dt className="text-text-dim">{t("wd.col.token")}</dt>
              <dd>{detail.token}</dd>
            </div>
            <div>
              <dt className="text-text-dim">{t("wd.col.amount")}</dt>
              <dd className="num">{detail.amount}</dd>
            </div>
            <div>
              <dt className="text-text-dim">{t("wd.fullDest")}</dt>
              <dd className="break-all font-mono text-xs">{detail.destination}</dd>
            </div>
            <div>
              <dt className="text-text-dim">{t("wd.col.status")}</dt>
              <dd>
                <StatusBadge code={detail.status} empty="kyc.party.unknown" />
              </dd>
            </div>
            <div>
              <dt className="text-text-dim">{t("wd.screen")}</dt>
              <dd>
                <StatusBadge code={detail.address_screening} empty="kyc.screen.none" />
              </dd>
            </div>
          </dl>
          {detail.token !== "VND" && (
            <div className="mt-3">
              <AddressScreeningForm
                tokens={tokens}
                token={detail.token}
                address={detail.destination}
                lockTarget
                onRecorded={async () => {
                  setMessage(t("action.recorded"));
                  await open(detail.id);
                  await load();
                  await loadScreenings();
                }}
              />
            </div>
          )}
          {detail.approver_a && detail.status === "awaiting_approval" && (
            <p className="mt-3 text-sm text-warn">{mine ? t("markets.stood") : t("dual.wait")}</p>
          )}
          <p className="mt-3 text-sm">
            <Link className="text-brand" href={`/accounts/${detail.account_id}?from=/withdrawals`}>
              {t("account.open")}
            </Link>
          </p>
          {detail.status === "awaiting_approval" && (
            <Button type="button" className="mt-4" disabled={!canApprove} onClick={() => void approve()}>
              {mine ? t("markets.stood") : detail.approver_a ? t("kyc.confirmSecond") : t("wd.approve")}
            </Button>
          )}
        </Drawer>
      )}
    </Shell>
  );
}
