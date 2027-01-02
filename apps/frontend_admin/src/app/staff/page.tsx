"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { ConfirmDestroy, Drawer, DualBlock, FilterBar, FilterField, Toast } from "@/components/desk";
import { Badge, Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { confirmingSeat, dualBody, dualMessage, loadStaff, opsJson, reasonError, type DualPending } from "@/lib/ops";
import { formatWhen, roleLabel, shortId } from "@/lib/labels";
import { useI18n } from "@/lib/i18n";

type Row = {
  id: string;
  display_name: string;
  roles: string[];
  disabled_at: string | null;
  is_system: boolean;
  signing_address?: string | null;
};
type Event = { role: string; action: string; actor_a: string; actor_b: string | null; at: string };

const ROLES = ["kyc", "market", "withdrawals", "reconciliation", "compliance", "support", "legal", "engineering"];

export default function StaffPage() {
  const { t, locale } = useI18n();
  const [rows, setRows] = useState<Row[]>([]);
  const [filter, setFilter] = useState("active");
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [detail, setDetail] = useState<Row | null>(null);
  const [events, setEvents] = useState<Event[]>([]);
  const [role, setRole] = useState("kyc");
  const [action, setAction] = useState("grant");
  const [reason, setReason] = useState("");
  const [account, setAccount] = useState("");
  const [confirm, setConfirm] = useState("");
  const [disablePending, setDisablePending] = useState<DualPending | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();

  async function load() {
    const { ok, body } = await opsJson<{ staff?: Row[] }>("/ops/staff");
    const next = ok ? (body.staff ?? []) : [];
    setRows(next);
    return next;
  }

  useEffect(() => {
    void load();
  }, []);

  async function open(row: Row) {
    setDetail(row);
    setConfirm("");
    setDisablePending(null);
    const { ok, body } = await opsJson<{ events?: Event[] }>(`/ops/staff/${row.id}/roles`);
    setEvents(ok ? (body.events ?? []) : []);
    const dual = await opsJson<{ open?: DualPending[] }>("/ops/dual");
    const waiting = dual.ok ? (dual.body.open ?? []) : [];
    const roleRow = waiting.find((item) => item.kind === "staff_role" && item.target?.startsWith(`${row.id}:`));
    if (roleRow?.target) {
      const parts = roleRow.target.split(":");
      if (parts[1]) setRole(parts[1]);
      if (parts[2]) setAction(parts[2]);
    }
    const subject = waiting.find((item) => item.kind === "staff_subject" && item.target?.startsWith(`${row.id}:`));
    const accountId = subject?.payload?.account_id;
    if (typeof accountId === "string") setAccount(accountId);
  }

  async function create() {
    const { ok } = await opsJson("/ops/staff", {
      method: "POST",
      body: JSON.stringify({ display_name: name, signing_address: address }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
    if (ok) {
      setName("");
      setAddress("");
      await load();
    }
  }

  async function grant(pending?: DualPending | null) {
    if (!detail && !pending?.payload) return;
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/staff/roles", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { staff_id: detail?.id, role, action })),
    });
    setMessage(
      dualMessage(ok, status, body.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
    if (ok && detail) {
      await open(detail);
      await load();
    }
  }

  async function disable(pending?: DualPending | null) {
    if (!detail && !pending?.payload) return;
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setMessage(t(problem));
    }
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/staff/disable", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { staff_id: detail?.id, reason })),
    });
    setMessage(
      dualMessage(ok, status, body.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
    if (ok) {
      const next = await load();
      const staffId = detail?.id ?? (typeof pending?.payload?.staff_id === "string" ? pending.payload.staff_id : null);
      const row = next.find((item) => item.id === staffId);
      if (row) await open(row);
      else setDetail(null);
    }
  }

  async function subject(pending?: DualPending | null) {
    if (!detail && !pending?.payload) return;
    if (!confirmingSeat(pending)) {
      const problem = reasonError(reason);
      if (problem) return setMessage(t(problem));
    }
    const { ok, status, body } = await opsJson<{ code?: string }>("/ops/staff/subject", {
      method: "POST",
      body: JSON.stringify(dualBody(pending, { staff_id: detail?.id, account_id: account, reason })),
    });
    setMessage(
      dualMessage(ok, status, body.code, t("action.recorded"), t("dual.wait"), t("kyc.self"), t("kyc.forbidden"))
    );
  }

  const visible = rows.filter((row) => {
    if (filter === "active") return !row.disabled_at;
    if (filter === "disabled") return Boolean(row.disabled_at);
    return true;
  });

  return (
    <Shell role="legal">
      <PageHeader title={t("nav.staff")} hint={t("staff.hint")} />
      <FilterBar>
        <FilterField label={t("staff.col.name")}>
          <select className={fieldClass} value={filter} onChange={(event) => setFilter(event.target.value)}>
            <option value="active">{t("staff.active")}</option>
            <option value="disabled">{t("staff.disabled")}</option>
            <option value="">{t("list.all")}</option>
          </select>
        </FilterField>
      </FilterBar>
      <Panel className="mb-4 max-w-lg space-y-3 p-4">
        <p className="text-sm font-medium">{t("staff.create")}</p>
        <input
          className={fieldClass}
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder={t("staff.col.name")}
        />
        <input
          className={fieldClass}
          value={address}
          onChange={(event) => setAddress(event.target.value)}
          placeholder={t("staff.address")}
        />
        <Button type="button" disabled={!staff?.may_approve} onClick={() => void create()}>
          {t("staff.create")}
        </Button>
      </Panel>
      <Panel>
        <table className="w-full text-sm">
          <thead>
            <tr className="border-b border-line">
              <th className={th}>{t("staff.col.name")}</th>
              <th className={th}>{t("staff.col.roles")}</th>
              <th className={th}>{t("alerts.col.state")}</th>
            </tr>
          </thead>
          <tbody>
            {visible.length === 0 && <EmptyRow colSpan={3}>{t("staff.empty")}</EmptyRow>}
            {visible.map((row) => (
              <tr
                key={row.id}
                className="cursor-pointer border-b border-line last:border-0 hover:bg-surface-2"
                onClick={() => void open(row)}
              >
                <td className={td}>{row.display_name}</td>
                <td className={td}>
                  {row.roles.length === 0 ? (
                    <span className="text-text-dim">{t("staff.none")}</span>
                  ) : (
                    <span className="flex flex-wrap gap-1">
                      {row.roles.map((item) => (
                        <Badge key={item} tone="neutral">
                          {roleLabel(item, t)}
                        </Badge>
                      ))}
                    </span>
                  )}
                </td>
                <td className={td}>{row.disabled_at ? t("staff.disabled") : t("staff.active")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Panel>
      <Toast text={message} />
      {detail && (
        <Drawer title={detail.display_name} onClose={() => setDetail(null)}>
          <p className="text-sm text-text-dim">{detail.signing_address}</p>
          <h3 className="mt-4 text-sm font-medium">{t("staff.status")}</h3>
          <p className="mt-2">
            <Badge tone={detail.disabled_at ? "danger" : "ok"}>
              {detail.disabled_at ? t("staff.disabled") : t("staff.active")}
            </Badge>
          </p>
          {detail.disabled_at && (
            <p className="mt-2 text-sm text-text-dim">
              {t("staff.disabledAt")} {formatWhen(detail.disabled_at, locale)}
            </p>
          )}
          {detail.is_system && <p className="mt-2 text-sm text-text-dim">{t("staff.statusSystem")}</p>}
          {!detail.is_system && detail.id === staff?.staff_id && !detail.disabled_at && (
            <p className="mt-2 text-sm text-text-dim">{t("staff.statusSelf")}</p>
          )}
          {!detail.is_system && !detail.disabled_at && detail.id !== staff?.staff_id && (
            <div className="mt-3 space-y-3">
              <ReasonBox value={reason} onChange={setReason} />
              <DualBlock
                role="legal"
                kind="staff_disable"
                target={detail.id}
                showConfirm={false}
                onPending={setDisablePending}
              />
              <ConfirmDestroy
                expect={detail.display_name}
                value={confirm}
                onChange={setConfirm}
                label={t("staff.disable")}
                disabled={!staff?.may_approve}
                onConfirm={() => void disable(disablePending)}
              />
            </div>
          )}
          <h3 className="mt-4 text-sm font-medium">{t("staff.history")}</h3>
          <ul className="mt-2 space-y-1 text-sm">
            {events.map((event, index) => (
              <li key={index}>
                {event.action === "revoke" ? t("staff.revoke") : t("staff.grant")} {roleLabel(event.role, t)}{" "}
                {formatWhen(event.at, locale)} {shortId(event.actor_a)}
              </li>
            ))}
          </ul>
          {!detail.is_system && !detail.disabled_at && (
            <div className="mt-4 space-y-3">
              <select className={fieldClass} value={role} onChange={(event) => setRole(event.target.value)}>
                {ROLES.map((item) => (
                  <option key={item} value={item}>
                    {roleLabel(item, t)}
                  </option>
                ))}
              </select>
              <select className={fieldClass} value={action} onChange={(event) => setAction(event.target.value)}>
                <option value="grant">{t("staff.grant")}</option>
                <option value="revoke">{t("staff.revoke")}</option>
              </select>
              <DualBlock
                role="legal"
                kind="staff_role"
                target={`${detail.id}:${role}:${action}`}
                disabled={!staff?.may_approve}
                onConfirm={(pending) => void grant(pending)}
                confirmLabel={action === "grant" ? t("staff.grant") : t("staff.revoke")}
              />
              {(detail.id === staff?.staff_id || detail.disabled_at) && (
                <ReasonBox value={reason} onChange={setReason} />
              )}
              <input
                className={fieldClass}
                value={account}
                onChange={(event) => setAccount(event.target.value)}
                placeholder={t("staff.account")}
              />
              <DualBlock
                role="legal"
                kind="staff_subject"
                target={`${detail.id}:${account}`}
                disabled={!staff?.may_approve || !account}
                onConfirm={(pending) => void subject(pending)}
                confirmLabel={t("staff.subject")}
              />
            </div>
          )}
        </Drawer>
      )}
    </Shell>
  );
}
