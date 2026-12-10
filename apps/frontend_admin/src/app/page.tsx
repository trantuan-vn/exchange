"use client";

import { FormEvent, useEffect, useState } from "react";
import { Shell } from "@/components/Shell";
import { hasRole, loadStaff, opsFetch, saveStaff, type Staff } from "@/lib/ops";

function Login() {
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (new URLSearchParams(window.location.search).get("expired")) {
      setError("Phiên đã hết hạn. Đăng nhập lại.");
    }
  }, []);
  const [busy, setBusy] = useState(false);

  async function enter(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    const ethereum = (window as Window & { ethereum?: { request: (args: unknown) => Promise<string | string[]> } }).ethereum;
    if (!ethereum) {
      setError("Không có quyền vào cổng này.");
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
      setError("Không có quyền vào cổng này.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="mx-auto mt-24 w-[420px] rounded-lg border border-line bg-surface p-6">
      <p className="text-sm text-text-dim">Sàn giao dịch</p>
      <h1 className="mt-2 text-xl">Cổng nhân sự</h1>
      <form onSubmit={enter} className="mt-6">
        <button type="submit" disabled={busy} className="w-full rounded-md bg-brand px-4 py-2 text-[#101412]">
          Ký và vào
        </button>
      </form>
      {error && <p className="mt-4 text-sm text-danger">{error}</p>}
    </main>
  );
}

function Today({ staff }: { staff: Staff }) {
  const [counts, setCounts] = useState<Record<string, number>>({});
  useEffect(() => {
    opsFetch("/ops/today")
      .then((response) => response.json())
      .then(setCounts)
      .catch(() => setCounts({}));
  }, []);
  const links = [
    hasRole(staff, "kyc") ? ["kyc", "/kyc", "Hồ sơ"] : null,
    hasRole(staff, "withdrawals") ? ["withdrawals", "/withdrawals", "Rút"] : null,
    hasRole(staff, "compliance") ? ["alerts", "/surveillance", "Cảnh báo"] : null,
    hasRole(staff, "support") ? ["complaints", "/complaints", "Khiếu nại"] : null,
  ].filter(Boolean) as [string, string, string][];
  return (
    <Shell>
      <h1 className="mb-4 text-xl">Việc hôm nay</h1>
      <ul className="space-y-2">
        {links.map(([key, href, label]) => (
          <li key={key}>
            <a href={href} className="text-brand">
              {label}: {counts[key] ?? 0}
            </a>
          </li>
        ))}
      </ul>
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
