"use client";

import { useEffect, useState } from "react";
import { ReasonBox, Shell } from "@/components/Shell";
import { hasRole, loadStaff, opsFetch, reasonError } from "@/lib/ops";

type Row = { account_id: string; party_kind: string | null; submitted_at: string | null; screening: string | null };

const SCREEN: Record<string, string> = {
  clear: "sạch",
  hit_pep: "người có ảnh hưởng chính trị",
  inconclusive: "chưa kết luận",
  hit_sanctions: "trùng trừng phạt",
};

export default function KycPage() {
  const [rows, setRows] = useState<Row[]>([]);
  const [view, setView] = useState<Record<string, unknown> | null>(null);
  const [reason, setReason] = useState("");
  const [actorB, setActorB] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const staff = typeof window === "undefined" ? null : loadStaff();
  const allowed = hasRole(staff, "kyc");

  useEffect(() => {
    if (!allowed) return;
    opsFetch("/ops/kyc/queue")
      .then((response) => response.json())
      .then((body) => setRows(body.queue ?? []))
      .catch(() => setRows([]));
  }, [allowed]);

  async function open(accountId: string) {
    const response = await opsFetch("/ops/kyc/view", { method: "POST", body: JSON.stringify({ account_id: accountId }) });
    setView(await response.json());
  }

  async function decide(accountId: string, status: string) {
    const problem = reasonError(reason);
    if (problem) {
      setMessage(problem);
      return;
    }
    const response = await opsFetch("/ops/kyc/decide", {
      method: "POST",
      body: JSON.stringify({ account_id: accountId, status, reason, actor_b: actorB || null }),
    });
    const body = await response.json().catch(() => ({}));
    if (!response.ok) setMessage(body.code === "SELF_APPROVAL" ? "Không được duyệt cả hai chỗ." : body.code === "APPROVAL_NEEDS_SECOND" ? "Hồ sơ này cần người thứ hai." : "Vai trò của bạn không làm việc này.");
    else setMessage("Đã ghi.");
  }

  return (
    <Shell role="kyc">
      <h1 className="mb-4 text-xl">Hồ sơ khách</h1>
      <ul className="space-y-2 text-sm">
        {rows.map((row) => (
          <li key={row.account_id} className="flex items-center justify-between border-b border-line py-2">
            <span>
              {row.account_id.slice(0, 8)} · {row.party_kind ?? "chưa rõ"} · {SCREEN[row.screening ?? ""] ?? "chưa sàng lọc"}
            </span>
            <button type="button" onClick={() => open(row.account_id)}>
              Mở
            </button>
          </li>
        ))}
      </ul>
      {view && <Dossier view={view} onClose={() => setView(null)} />}
      <div className="mt-6 max-w-lg space-y-3">
        <ReasonBox value={reason} onChange={setReason} />
        <input value={actorB} onChange={(event) => setActorB(event.target.value)} placeholder="Người thứ hai" className="w-full rounded-md border border-line bg-surface p-2" />
        <button type="button" disabled={!staff?.may_approve} className="rounded-md border border-line px-3 py-2" onClick={() => rows[0] && decide(rows[0].account_id, "approved")}>
          Xác nhận chỗ thứ hai
        </button>
        {!staff?.may_approve && <p className="text-sm text-warn">Chưa được duyệt trong 24 giờ đầu.</p>}
        {message && <p className="text-sm">{message}</p>}
      </div>
    </Shell>
  );
}

function Dossier({ view, onClose }: { view: Record<string, unknown>; onClose: () => void }) {
  const staff = loadStaff();
  const documents = Array.isArray(view.documents) ? view.documents : [];
  return (
    <section className="mt-4 rounded-md border border-line p-3">
      <button type="button" onClick={onClose}>
        Đóng
      </button>
      <p className="text-sm">Trạng thái {String(view.status)}</p>
      <div className="mt-3 grid gap-3">
        {documents.map((document) => {
          const row = document as { id?: string; content_type?: string; bytes_base64?: string };
          if (!row.bytes_base64) return null;
          return (
            <div key={row.id} className="relative inline-block">
              {/* Watermark stays in the browser. Closing the page drops the image. */}
              <img alt="" src={`data:${row.content_type};base64,${row.bytes_base64}`} className="max-h-64" />
              <span className="pointer-events-none absolute inset-0 flex items-center justify-center text-sm text-warn">
                {staff?.display_name} {new Date().toLocaleString("vi-VN")}
              </span>
            </div>
          );
        })}
      </div>
    </section>
  );
}
