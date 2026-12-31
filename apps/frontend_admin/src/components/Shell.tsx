"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { usePathname } from "next/navigation";
import {
  ArrowUpFromLine,
  BarChart3,
  Bell,
  Coins,
  FileBarChart,
  IdCard,
  LayoutDashboard,
  LogOut,
  MessagesSquare,
  Percent,
  Landmark,
  Scale,
  ScrollText,
  ShieldOff,
  SlidersHorizontal,
  Timer,
  Users,
  Wrench,
} from "lucide-react";
import { hasRole, loadStaff, logoutStaff, opsJson, type Staff } from "@/lib/ops";
import { roleKey } from "@/lib/labels";
import { useI18n, type Key } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { BrandMark } from "./BrandMark";
import { Preferences } from "./Preferences";

const NAV: { href: string; label: Key; roles: string[]; icon: React.ComponentType<{ className?: string }> }[] = [
  { href: "/", label: "nav.today", roles: [], icon: LayoutDashboard },
  { href: "/kyc", label: "nav.kyc", roles: ["kyc"], icon: IdCard },
  { href: "/markets", label: "nav.markets", roles: ["market", "legal", "reconciliation"], icon: Candles },
  { href: "/assets", label: "nav.assets", roles: ["market", "reconciliation", "legal"], icon: Coins },
  { href: "/fees", label: "nav.fees", roles: ["market"], icon: Percent },
  { href: "/house", label: "nav.house", roles: ["market", "reconciliation", "legal"], icon: Landmark },
  { href: "/withdrawals", label: "nav.withdrawals", roles: ["withdrawals"], icon: ArrowUpFromLine },
  { href: "/reconciliation", label: "nav.recon", roles: ["reconciliation"], icon: Scale },
  { href: "/surveillance", label: "nav.alerts", roles: ["compliance"], icon: Bell },
  { href: "/complaints", label: "nav.complaints", roles: ["support"], icon: MessagesSquare },
  { href: "/publications", label: "nav.publications", roles: ["legal", "market"], icon: ScrollText },
  { href: "/staff", label: "nav.staff", roles: ["legal"], icon: Users },
  { href: "/reports", label: "nav.reports", roles: ["legal"], icon: FileBarChart },
  {
    href: "/risk",
    label: "nav.risk",
    roles: ["legal", "reconciliation", "support", "compliance", "market"],
    icon: SlidersHorizontal,
  },
  {
    href: "/statistics",
    label: "nav.statistics",
    roles: ["market", "legal", "compliance", "reconciliation", "support"],
    icon: BarChart3,
  },
  { href: "/engineering", label: "nav.engineering", roles: ["engineering"], icon: Wrench },
  { href: "/pilot", label: "nav.pilot", roles: [], icon: Scale },
  { href: "/foreign", label: "nav.foreign", roles: [], icon: Scale },
];

export function Shell({ role, roles, children }: { role?: string; roles?: string[]; children: React.ReactNode }) {
  const { t } = useI18n();
  const [staff, setStaff] = useState<Staff | null>(null);
  const [ready, setReady] = useState(false);
  const [houseOn, setHouseOn] = useState(false);
  const pathname = usePathname();

  useEffect(() => {
    const current = loadStaff();
    setStaff(current);
    setReady(true);
    if (!current) window.location.assign("/?expired=1");
    const timer = window.setInterval(() => {
      const next = loadStaff();
      if (!next) window.location.assign("/?expired=1");
      setStaff(next);
    }, 15000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!staff) return;
    if (!["market", "reconciliation", "legal"].some((name) => hasRole(staff, name))) return;
    void opsJson<{ house_enabled?: boolean }>("/ops/pilot").then(({ ok, body }) => {
      if (ok) setHouseOn(Boolean(body.house_enabled));
    });
  }, [staff]);

  if (!ready || !staff) {
    return (
      <main className="flex min-h-dvh items-center justify-center text-sm text-text-dim">{t("login.entering")}</main>
    );
  }

  const needed = roles ?? (role ? [role] : []);
  const allowed = needed.length === 0 || needed.some((name) => hasRole(staff, name));
  const remaining = new Date(staff.expires_at).getTime() - Date.now();
  const warn = remaining < 30 * 60 * 1000;
  const minutes = Math.max(0, Math.floor(remaining / 60000));
  const items = NAV.filter((item) => {
    const licensedForeign = staff.venue_id !== "vn" && staff.venue_id !== "internal";
    if (item.href === "/foreign" && !licensedForeign) return false;
    if (item.href === "/pilot" && licensedForeign) return false;
    if (item.href === "/house" && !houseOn) return false;
    return item.roles.length === 0 || item.roles.some((name) => hasRole(staff, name));
  });

  return (
    <div className="flex min-h-dvh bg-canvas text-text">
      <aside className="sticky top-0 hidden h-dvh w-[232px] shrink-0 flex-col border-r border-line bg-surface md:flex">
        <div className="flex h-12 items-center border-b border-line px-3">
          <BrandMark wordmark={t("brand.name")} caption={t("brand.gate")} />
        </div>
        <nav className="flex flex-1 flex-col gap-0.5 overflow-y-auto p-2">
          {items.map((item) => (
            <NavLink key={item.href} item={item} active={navActive(pathname, item.href)} />
          ))}
        </nav>
        <div className="border-t border-line px-3 py-3">
          <p className="truncate text-sm">{staff.display_name}</p>
          <p className="truncate text-xs text-text-dim">
            {t("header.book")} {staff.venue_id}
          </p>
        </div>
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex h-12 items-center gap-3 border-b border-line bg-canvas/95 px-3 backdrop-blur-sm md:px-4">
          <BrandMark wordmark={t("brand.name")} markOnly className="md:hidden" />
          <span className="hidden items-center gap-2 text-sm sm:inline-flex">
            <span className="text-text-dim">{t("header.book")}</span>
            <span className="rounded-md bg-surface-2 px-1.5 py-0.5 font-mono text-xs">{staff.venue_id}</span>
          </span>
          <span className="hidden max-w-32 truncate text-sm sm:inline">{staff.display_name}</span>
          <span className="hidden min-w-0 flex-1 items-center gap-1 overflow-x-auto sm:flex">
            {staff.roles.map((roleName) => (
              <RoleChip key={roleName} role={roleName} />
            ))}
          </span>
          <span
            className={cn(
              "ml-auto inline-flex items-center gap-1.5 text-sm tabular-nums",
              warn ? "text-warn" : "text-text-dim"
            )}
          >
            <Timer className="h-3.5 w-3.5" />
            {minutes} {t("header.minutes")}
          </span>
          <Preferences />
          <button
            type="button"
            className="inline-flex h-8 items-center gap-1.5 rounded-md border border-line bg-surface-2 px-2.5 text-sm text-text transition-colors duration-150 hover:bg-canvas"
            onClick={() => {
              void logoutStaff().then(() => window.location.assign("/"));
            }}
          >
            <LogOut className="h-3.5 w-3.5" />
            {t("header.logout")}
          </button>
        </header>
        <nav className="flex gap-1 overflow-x-auto border-b border-line px-2 py-1 md:hidden">
          {items.map((item) => (
            <NavLink key={item.href} item={item} active={navActive(pathname, item.href)} compact />
          ))}
        </nav>
        {!staff.may_approve && (
          <p className="border-b border-warn/30 bg-warn/10 px-4 py-2 text-sm text-warn">{t("header.cooloff")}</p>
        )}
        <div className="mx-auto w-full max-w-6xl flex-1 p-4 md:p-6">
          {allowed ? (
            children
          ) : (
            <div className="flex min-h-[40vh] flex-col items-center justify-center gap-2 text-center">
              <ShieldOff className="h-5 w-5 text-text-dim" />
              <p>{t("header.forbidden")}</p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function navActive(pathname: string, href: string): boolean {
  if (href === "/") return pathname === "/";
  return pathname === href || pathname.startsWith(`${href}/`);
}

function NavLink({
  item,
  active,
  compact = false,
}: {
  item: (typeof NAV)[number];
  active: boolean;
  compact?: boolean;
}) {
  const { t } = useI18n();
  const Icon = item.icon;
  return (
    <Link
      href={item.href}
      className={cn(
        "relative inline-flex items-center gap-2 rounded-md text-sm transition-colors duration-150",
        compact ? "shrink-0 px-2 py-1.5" : "px-2 py-2",
        active ? "bg-brand/15 text-text" : "text-text-dim hover:bg-surface-2 hover:text-text"
      )}
    >
      {active && !compact && <span className="absolute bottom-1.5 left-0 top-1.5 w-0.5 rounded-full bg-brand" />}
      <Icon className="h-3.5 w-3.5 shrink-0" />
      <span className={compact ? "whitespace-nowrap" : undefined}>{t(item.label)}</span>
    </Link>
  );
}

function RoleChip({ role }: { role: string }) {
  const { t } = useI18n();
  const key = roleKey(role);
  return (
    <span className="shrink-0 rounded-md bg-surface-2 px-1.5 py-0.5 text-xs text-text-dim">{key ? t(key) : role}</span>
  );
}

function Candles({ className }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" className={className} fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
      <path d="M8 6v12M8 9h2.5v6H8M16 4v16M13.5 8H16v7h-2.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

export function ReasonBox({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const { t } = useI18n();
  const digits = (value.match(/\d{9}/) || [])[0];
  return (
    <label className="block text-sm">
      <span className="text-xs text-text-dim">{t("reason.label")}</span>
      <textarea
        value={value}
        maxLength={200}
        onChange={(event) => onChange(event.target.value)}
        className="mt-1 h-24 w-full resize-y rounded-md border border-line bg-surface-2 p-2 text-sm text-text outline-none"
      />
      <span className="mt-1 flex items-center justify-between gap-3 text-xs">
        <span className="text-danger">{digits ? t("reason.digits") : ""}</span>
        <span className="num text-text-dim">{value.length}/200</span>
      </span>
    </label>
  );
}
