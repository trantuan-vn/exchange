"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { ConfirmDestroy, Drawer, DualBlock, FilterBar, FilterField, Toast } from "@/components/desk";
import { Badge, Button, EmptyRow, PageHeader, Panel, fieldClass, td, th } from "@/components/ui";
import { loadStaff, opsJson, reasonError } from "@/lib/ops";
import { formatWhen, roleKey, shortId } from "@/lib/labels";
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
  const [actorB, setActorB] = useState("");
  const [reason, setReason] = useState("");
  const [account, setAccount] = useState("");
  const [confirm, setConfirm] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();

  async function load() {
    const { ok, body } = await opsJson<{ staff?: Row[] }>("/ops/staff");
    setRows(ok ? (body.staff ?? []) : []);
  }

  useEffect(() => {
    void load();
  }, []);

  async function open(row: Row) {
    setDetail(row);
    const { ok, body } = await opsJson<{ events?: Event[] }>(`/ops/staff/${row.id}/roles`);
    setEvents(ok ? (body.events ?? []) : []);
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

  async function grant() {
    if (!detail) return;
    const { ok, body } = await opsJson<{ code?: string }>("/ops/staff/roles", {
      method: "POST",
      body: JSON.stringify({ staff_id: detail.id, role, action, actor_b: actorB }),
    });
    setMessage(ok ? t("action.recorded") : body.code === "SELF_APPROVAL" ? t("kyc.self") : t("kyc.forbidden"));
    if (ok) {
      await open(detail);
      await load();
    }
  }

  async function disable() {
    if (!detail) return;
    const problem = reasonError(reason);
    if (problem) return setMessage(t(problem));
    const { ok } = await opsJson("/ops/staff/disable", {
      method: "POST",
      body: JSON.stringify({ staff_id: detail.id, actor_b: actorB, reason }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
    if (ok) {
      setDetail(null);
      await load();
    }
  }

  async function subject() {
    if (!detail) return;
    const problem = reasonError(reason);
    if (problem) return setMessage(t(problem));
    const { ok } = await opsJson("/ops/staff/subject", {
      method: "POST",
      body: JSON.stringify({ staff_id: detail.id, account_id: account, actor_b: actorB, reason }),
    });
    setMessage(ok ? t("action.recorded") : t("kyc.forbidden"));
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
                      {row.roles.map((item) => {
                        const key = roleKey(item);
                        return (
                          <Badge key={item} tone="neutral">
                            {key ? t(key) : item}
                          </Badge>
                        );
                      })}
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
          <h3 className="mt-4 text-sm font-medium">{t("staff.history")}</h3>
          <ul className="mt-2 space-y-1 text-sm">
            {events.map((event, index) => (
              <li key={index}>
                {event.action} {event.role} {formatWhen(event.at, locale)} {shortId(event.actor_a)}
              </li>
            ))}
          </ul>
          {!detail.is_system && !detail.disabled_at && (
            <div className="mt-4 space-y-3">
              <select className={fieldClass} value={role} onChange={(event) => setRole(event.target.value)}>
                {ROLES.map((item) => (
                  <option key={item} value={item}>
                    {item}
                  </option>
                ))}
              </select>
              <select className={fieldClass} value={action} onChange={(event) => setAction(event.target.value)}>
                <option value="grant">{t("staff.grant")}</option>
                <option value="revoke">{t("staff.revoke")}</option>
              </select>
              <DualBlock
                role="legal"
                actorB={actorB}
                onActorB={setActorB}
                disabled={!staff?.may_approve || detail.id === actorB}
                onConfirm={() => void grant()}
                confirmLabel={action === "grant" ? t("staff.grant") : t("staff.revoke")}
              />
              <ReasonBox value={reason} onChange={setReason} />
              <input
                className={fieldClass}
                value={account}
                onChange={(event) => setAccount(event.target.value)}
                placeholder={t("staff.account")}
              />
              <Button type="button" disabled={!staff?.may_approve || !actorB} onClick={() => void subject()}>
                {t("staff.subject")}
              </Button>
              {detail.id !== staff?.staff_id && (
                <ConfirmDestroy
                  expect={detail.display_name}
                  value={confirm}
                  onChange={setConfirm}
                  label={t("staff.disable")}
                  disabled={!staff?.may_approve || !actorB}
                  onConfirm={() => void disable()}
                />
              )}
            </div>
          )}
        </Drawer>
      )}
    </Shell>
  );
}
