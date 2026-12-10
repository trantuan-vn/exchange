"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { usePathname } from "next/navigation";
import { clearStaff, hasRole, loadStaff, type Staff } from "@/lib/ops";

const NAV = [
  { href: "/", label: "Việc hôm nay", role: "" },
  { href: "/kyc", label: "Hồ sơ khách", role: "kyc" },
  { href: "/markets", label: "Thị trường", role: "market" },
  { href: "/withdrawals", label: "Hàng rút", role: "withdrawals" },
  { href: "/reconciliation", label: "Đối soát", role: "reconciliation" },
  { href: "/surveillance", label: "Cảnh báo", role: "compliance" },
  { href: "/complaints", label: "Khiếu nại", role: "support" },
  { href: "/publications", label: "Quy trình và công bố", role: "legal" },
  { href: "/staff", label: "Nhân sự", role: "legal" },
  { href: "/reports", label: "Báo cáo", role: "legal" },
  { href: "/engineering", label: "Kỹ thuật", role: "engineering" },
];

export function Shell({ role, children }: { role?: string; children: React.ReactNode }) {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [ready, setReady] = useState(false);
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

  if (!ready || !staff) return <main className="p-8 text-text-dim">Đang vào cổng</main>;
  const allowed = !role || hasRole(staff, role);
  const remaining = new Date(staff.expires_at).getTime() - Date.now();
  const warn = remaining < 30 * 60 * 1000;
  return (
    <div className="flex min-h-dvh">
      <aside className="w-[232px] shrink-0 border-r border-line bg-surface p-3">
        <p className="px-2 py-3 text-sm">Sàn giao dịch</p>
        <nav className="flex flex-col gap-1 text-sm">
          {NAV.filter((item) => !item.role || hasRole(staff, item.role)).map((item) => (
            <Link
              key={item.href}
              href={item.href}
              className={pathname === item.href ? "rounded-md bg-surface-2 px-2 py-2" : "rounded-md px-2 py-2 text-text-dim"}
            >
              {item.label}
            </Link>
          ))}
        </nav>
      </aside>
      <div className="min-w-0 flex-1">
        <header className="flex h-12 items-center justify-between border-b border-line px-4 text-sm">
          <span>Sổ {staff.venue_id}</span>
          <span>{staff.display_name}</span>
          <span className="text-text-dim">{staff.roles.join(" · ")}</span>
          <span className={warn ? "text-warn" : "text-text-dim"}>
            {Math.max(0, Math.floor(remaining / 60000))} phút
          </span>
          <button
            type="button"
            onClick={() => {
              clearStaff();
              window.location.assign("/");
            }}
          >
            Thoát
          </button>
        </header>
        {!staff.may_approve && <p className="bg-surface px-4 py-2 text-sm text-warn">Chưa được duyệt trong 24 giờ đầu.</p>}
        <div className="p-4">{allowed ? children : <p>Bạn không có vai trò này</p>}</div>
      </div>
    </div>
  );
}

export function ReasonBox({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const digits = (value.match(/\d{9}/) || [])[0];
  return (
    <label className="block text-sm">
      Lý do
      <textarea
        value={value}
        maxLength={200}
        onChange={(event) => onChange(event.target.value)}
        className="mt-1 h-24 w-full rounded-md border border-line bg-surface p-2"
      />
      <span className="text-xs text-text-dim">{value.length}/200</span>
      {digits && <span className="ml-2 text-xs text-danger">Không được có 9 chữ số liên tiếp.</span>}
    </label>
  );
}
