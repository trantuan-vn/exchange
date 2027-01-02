"use client";

import { FormEvent, useEffect, useState } from "react";
import Link from "next/link";
import {
  ArrowUpFromLine,
  Bell,
  CandlestickChart,
  IdCard,
  Landmark,
  MessagesSquare,
  Scale,
  ScrollText,
  type LucideIcon,
} from "lucide-react";
import { DualPayload, dualKindLabel } from "@/components/desk";
import { Shell } from "@/components/Shell";
import { BrandMark } from "@/components/BrandMark";
import { Preferences } from "@/components/Preferences";
import { Badge, PageHeader } from "@/components/ui";
import {
  hasRole,
  loadStaff,
  opsBase,
  opsJson,
  opsSessionMessage,
  saveStaff,
  type DualPending,
  type Staff,
} from "@/lib/ops";
import { useI18n, type Key } from "@/lib/i18n";
import { cn } from "@/lib/utils";

function Login() {
  const { t } = useI18n();
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (new URLSearchParams(window.location.search).get("expired")) {
      setError(t("login.expired"));
    }
  }, [t]);
  const [busy, setBusy] = useState(false);

  async function enter(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    const ethereum = (window as Window & { ethereum?: { request: (args: unknown) => Promise<string | string[]> } })
      .ethereum;
    if (!ethereum) {
      setError(t("login.denied"));
      setBusy(false);
      return;
    }
    try {
      const accounts = (await ethereum.request({ method: "eth_requestAccounts" })) as string[];
      const address = accounts[0]?.toLowerCase();
      if (!address) throw new Error("no address");
      const nonce = crypto.randomUUID().replaceAll("-", "");
      const issued = Date.now();
      const message = opsSessionMessage(address, nonce, issued);
      const hex = `0x${Array.from(message)
        .map((char) => char.charCodeAt(0).toString(16).padStart(2, "0"))
        .join("")}`;
      const signature = (await ethereum.request({ method: "personal_sign", params: [hex, address] })) as string;
      const response = await fetch(`${opsBase()}/ops/session`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ signing_address: address, nonce, issued_at: issued, signature }),
      });
      if (!response.ok) throw new Error("denied");
      saveStaff(await response.json());
      window.location.assign("/");
    } catch {
      setError(t("login.denied"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="relative flex min-h-dvh items-center justify-center bg-canvas px-4">
      <div className="absolute right-4 top-4">
        <Preferences labeled />
      </div>
      <div className="w-full max-w-[420px] rounded-lg border border-line bg-surface p-6">
        <BrandMark wordmark={t("brand.name")} />
        <h1 className="mt-4 text-xl font-medium tracking-tight">{t("brand.gate")}</h1>
        <form onSubmit={enter} className="mt-6">
          <button
            type="submit"
            disabled={busy}
            className="h-9 w-full rounded-md bg-brand text-sm font-medium text-[#0e1110] transition-colors duration-150 hover:bg-brand/90 disabled:opacity-50"
          >
            {t("login.sign")}
          </button>
        </form>
        {error && <p className="mt-4 text-sm text-danger">{error}</p>}
      </div>
    </main>
  );
}

type RiskToday = {
  trading_halted?: boolean;
  markets_halted?: number;
  reconciliation_dirty?: boolean;
  withdrawals_halted?: string[];
  alerts_open_over_4h?: number;
  incident_unpublished?: { id: string; opened_at: string } | null;
  house_dominance_open?: number;
  go_live_blocked?: string | null;
};

function dualHref(row: DualPending) {
  const kind = row.kind ?? "";
  const target = row.target ?? "";
  if (kind.startsWith("fiat_unmatched") || kind === "halt_clear" || kind === "sweep" || kind === "pool_sweep") {
    return "/reconciliation";
  }
  if (kind === "kyc_decide") return `/accounts/${target.split(":")[0]}`;
  if (kind === "account_risk") return `/accounts/${target}`;
  if (kind.startsWith("staff_")) return "/staff";
  if (kind === "market_create" || kind === "book_halt" || kind === "book_resume") return "/markets";
  if (kind === "market_status" || kind === "cancel_open" || kind === "go_live") {
    return `/markets/${encodeURIComponent(target.split(":")[0] ?? target)}?tab=status`;
  }
  if (kind === "market_params") {
    return `/markets/${encodeURIComponent(target.split(":")[0] ?? target)}?tab=params`;
  }
  if (kind === "market_edit" || kind === "market_remove") {
    return `/markets/${encodeURIComponent(target.split(":")[0] ?? target)}?tab=draft`;
  }
  if (kind === "asset_create") return "/assets?tab=create";
  if (kind === "venue_bank") return "/assets?tab=banks";
  if (kind === "fiat_feed") return "/assets?tab=feed";
  if (kind === "asset_edit" || kind === "asset_remove") {
    return `/assets?token=${encodeURIComponent(target.split(":")[0] ?? target)}&tab=draft`;
  }
  if (kind === "asset_policy") {
    return `/assets?token=${encodeURIComponent(target.split(":")[0] ?? target)}&tab=policy`;
  }
  if (kind === "chain_source") {
    return `/assets?token=${encodeURIComponent(target.split(":")[0] ?? target)}&tab=sources`;
  }
  if (kind === "operating_address") {
    return `/assets?token=${encodeURIComponent(target.split(":")[0] ?? target)}&tab=addresses`;
  }
  if (kind.startsWith("asset_")) return "/assets";
  if (kind === "disclosure" || kind === "procedure" || kind === "incident_drill") return "/publications";
  if (kind.startsWith("pilot_") || kind === "house_open" || kind === "filing") return "/pilot";
  if (kind === "venue_seal" || kind.startsWith("foreign_") || kind === "tax_policy" || kind === "liquidity_permit") {
    return "/foreign";
  }
  if (kind === "param_house_limits") return "/house";
  if (kind === "param_tax") return "/risk?tab=tax";
  if (kind === "param_complaints") return "/risk?tab=complaints";
  if (kind === "param_surveillance") return "/risk?tab=surveillance";
  if (kind === "param_fx_rate") return "/risk?tab=fx_rate";
  if (kind === "param_price_mark") return "/risk?tab=price_marks";
  if (kind === "param_compliance") return "/risk?tab=travel_rule";
  if (kind === "param_risk_caps" || kind === "param_user_bots") return "/risk?tab=risk_caps";
  if (kind.startsWith("param_")) return "/risk";
  return "/";
}

function Today({ staff }: { staff: Staff }) {
  const { t } = useI18n();
  const [counts, setCounts] = useState<Record<string, number>>({});
  const [risk, setRisk] = useState<RiskToday>({});
  const [waiting, setWaiting] = useState<DualPending[]>([]);

  useEffect(() => {
    let timer = 0;
    const load = () => {
      if (document.visibilityState !== "visible") return;
      void opsJson<Record<string, number>>("/ops/today").then(({ ok, body }) => {
        if (ok) setCounts(body);
      });
      void opsJson<RiskToday>("/ops/risk/today").then(({ ok, body }) => {
        if (ok) setRisk(body);
      });
      void opsJson<{ open?: DualPending[] }>("/ops/dual").then(({ ok, body }) => {
        if (ok) setWaiting((body.open ?? []).filter((row) => row.actor_a !== staff.staff_id));
      });
    };
    load();
    timer = window.setInterval(load, 15000);
    document.addEventListener("visibilitychange", load);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", load);
    };
  }, []);

  const links = [
    hasRole(staff, "kyc") ? (["kyc", "/kyc", "today.kyc", IdCard] as const) : null,
    hasRole(staff, "withdrawals")
      ? (["withdrawals", "/withdrawals", "today.withdrawals", ArrowUpFromLine] as const)
      : null,
    hasRole(staff, "compliance") ? (["alerts", "/surveillance?open=true", "today.alerts", Bell] as const) : null,
    hasRole(staff, "support") ? (["complaints", "/complaints", "today.complaints", MessagesSquare] as const) : null,
    hasRole(staff, "market") || hasRole(staff, "reconciliation")
      ? (["markets", "/markets?status=halt", "today.markets", CandlestickChart] as const)
      : null,
    hasRole(staff, "reconciliation") ? (["reconciliation", "/reconciliation", "today.recon", Scale] as const) : null,
    hasRole(staff, "legal") || hasRole(staff, "market")
      ? (["incidents", "/publications", "today.incidents", ScrollText] as const)
      : null,
    hasRole(staff, "legal") ||
    hasRole(staff, "engineering") ||
    hasRole(staff, "reconciliation") ||
    hasRole(staff, "compliance") ||
    hasRole(staff, "market")
      ? (["pilot", "/pilot", "today.pilot", Landmark] as const)
      : null,
  ].filter(Boolean) as [string, string, Key, LucideIcon][];

  const overdue =
    risk.incident_unpublished &&
    Date.now() - new Date(risk.incident_unpublished.opened_at).getTime() > 24 * 60 * 60 * 1000;
  const strip = [
    risk.trading_halted !== undefined
      ? {
          href: "/markets",
          label: "risk.halted" as Key,
          value: risk.trading_halted ? t("risk.open") : t("risk.clean"),
          tone: risk.trading_halted ? "danger" : "ok",
        }
      : null,
    risk.markets_halted !== undefined
      ? {
          href: "/markets?status=halt",
          label: "risk.marketsHalt" as Key,
          value: String(risk.markets_halted),
          tone: risk.markets_halted > 0 ? "danger" : "ok",
        }
      : null,
    risk.reconciliation_dirty !== undefined
      ? {
          href: "/reconciliation",
          label: "risk.dirty" as Key,
          value: risk.reconciliation_dirty ? t("risk.open") : t("risk.clean"),
          tone: risk.reconciliation_dirty ? "danger" : "ok",
        }
      : null,
    risk.withdrawals_halted !== undefined
      ? {
          href: "/reconciliation",
          label: "risk.wdHalt" as Key,
          value: risk.withdrawals_halted.length ? risk.withdrawals_halted.join(", ") : t("risk.clean"),
          tone: risk.withdrawals_halted.length ? "danger" : "ok",
        }
      : null,
    risk.alerts_open_over_4h !== undefined
      ? {
          href: "/surveillance?open=true&overdue=1",
          label: "risk.alerts4h" as Key,
          value: String(risk.alerts_open_over_4h),
          tone: risk.alerts_open_over_4h > 0 ? "danger" : "ok",
        }
      : null,
    risk.incident_unpublished !== undefined
      ? {
          href: "/publications",
          label: "risk.incident" as Key,
          value: risk.incident_unpublished ? t("risk.open") : t("risk.clean"),
          tone: !risk.incident_unpublished ? "ok" : overdue ? "danger" : "warn",
        }
      : null,
    risk.house_dominance_open !== undefined
      ? {
          href: "/surveillance?open=true&rule=house_dominance",
          label: "risk.houseDom" as Key,
          value: String(risk.house_dominance_open),
          tone: risk.house_dominance_open > 0 ? "danger" : "ok",
        }
      : null,
    risk.go_live_blocked !== undefined
      ? {
          href: "/markets",
          label: "risk.goLive" as Key,
          value: risk.go_live_blocked ?? t("risk.clean"),
          tone: risk.go_live_blocked ? "warn" : "ok",
        }
      : null,
  ].filter(Boolean) as { href: string; label: Key; value: string; tone: "ok" | "warn" | "danger" }[];

  return (
    <Shell>
      <PageHeader title={t("nav.today")} hint={t("today.hint")} />
      {waiting.length > 0 && (
        <section className="mb-4">
          <h2 className="mb-2 text-sm text-text-dim">{t("dual.queue")}</h2>
          <ul className="space-y-2">
            {waiting.map((row) => (
              <li key={`${row.kind}:${row.target}`}>
                <Link
                  href={dualHref(row)}
                  className="block rounded-lg border border-line bg-surface p-3 text-sm hover:bg-surface-2"
                >
                  <span className="font-medium">{dualKindLabel(row.kind, t)}</span>
                  {row.target && row.target !== "venue" ? <span className="text-text-dim"> · {row.target}</span> : null}
                  <span className="mt-2 block">
                    <DualPayload payload={row.payload} />
                  </span>
                  {row.reason ? <span className="mt-1 block text-text-dim">{row.reason}</span> : null}
                </Link>
              </li>
            ))}
          </ul>
        </section>
      )}
      {strip.length > 0 && (
        <section className="mb-4">
          <h2 className="mb-2 text-sm text-text-dim">{t("today.risk")}</h2>
          <ul className="grid gap-2 sm:grid-cols-2 xl:grid-cols-4">
            {strip.map((item) => (
              <li key={item.label}>
                <Link
                  href={item.href}
                  className={cn(
                    "block rounded-lg border bg-surface p-3 transition-colors duration-150 hover:bg-surface-2",
                    item.tone === "danger" && "border-danger/40",
                    item.tone === "warn" && "border-warn/40",
                    item.tone === "ok" && "border-line"
                  )}
                >
                  <span className="flex items-center justify-between gap-2 text-sm text-text-dim">
                    {t(item.label)}
                    <Badge tone={item.tone}>{item.value}</Badge>
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        </section>
      )}
      {hasRole(staff, "engineering") && links.length === 0 ? (
        <p className="text-sm">
          <Link href="/engineering" className="text-brand">
            {t("today.engineering")}
          </Link>
        </p>
      ) : links.length === 0 ? (
        <p className="text-sm text-text-dim">{t("today.empty")}</p>
      ) : (
        <ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
          {links.map(([key, href, label, Icon]) => (
            <li key={key}>
              <Link
                href={href}
                className="block rounded-lg border border-line bg-surface p-4 transition-colors duration-150 hover:bg-surface-2"
              >
                <span className="flex items-center justify-between text-sm text-text-dim">
                  {t(label)}
                  <Icon className="h-4 w-4" />
                </span>
                <span className="num mt-4 block text-2xl font-semibold tracking-tight">{counts[key] ?? 0}</span>
              </Link>
            </li>
          ))}
        </ul>
      )}
    </Shell>
  );
}

export default function HomePage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [ready, setReady] = useState(false);
  useEffect(() => {
    setStaff(loadStaff());
    setReady(true);
  }, []);
  if (!ready) return null;
  if (!staff) return <Login />;
  return <Today staff={staff} />;
}
