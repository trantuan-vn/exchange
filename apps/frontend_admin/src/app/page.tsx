"use client";

import { FormEvent, useEffect, useState } from "react";
import Link from "next/link";
import { ArrowUpFromLine, Bell, IdCard, MessagesSquare, type LucideIcon } from "lucide-react";
import { Shell } from "@/components/Shell";
import { BrandMark } from "@/components/BrandMark";
import { Preferences } from "@/components/Preferences";
import { PageHeader } from "@/components/ui";
import { hasRole, loadStaff, opsFetch, saveStaff, type Staff } from "@/lib/ops";
import { useI18n, type Key } from "@/lib/i18n";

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
    const ethereum = (window as Window & { ethereum?: { request: (args: unknown) => Promise<string | string[]> } }).ethereum;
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
      const message = `ops-session\n${address}\n${nonce}\n${issued}`;
      const hex = `0x${Array.from(message).map((char) => char.charCodeAt(0).toString(16).padStart(2, "0")).join("")}`;
      const signature = (await ethereum.request({ method: "personal_sign", params: [hex, address] })) as string;
      const response = await fetch(`${process.env.NEXT_PUBLIC_OPS_BASE_URL || "http://127.0.0.1:8002"}/ops/session`, {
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

function Today({ staff }: { staff: Staff }) {
  const { t } = useI18n();
  const [counts, setCounts] = useState<Record<string, number>>({});
  useEffect(() => {
    opsFetch("/ops/today")
      .then((response) => response.json())
      .then(setCounts)
      .catch(() => setCounts({}));
  }, []);
  const links = [
    hasRole(staff, "kyc") ? (["kyc", "/kyc", "today.kyc", IdCard] as const) : null,
    hasRole(staff, "withdrawals") ? (["withdrawals", "/withdrawals", "today.withdrawals", ArrowUpFromLine] as const) : null,
    hasRole(staff, "compliance") ? (["alerts", "/surveillance", "today.alerts", Bell] as const) : null,
    hasRole(staff, "support") ? (["complaints", "/complaints", "today.complaints", MessagesSquare] as const) : null,
  ].filter(Boolean) as [string, string, Key, LucideIcon][];
  return (
    <Shell>
      <PageHeader title={t("nav.today")} hint={t("today.hint")} />
      {links.length === 0 ? (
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
