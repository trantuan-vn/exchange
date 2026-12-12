"use client";

import { useCallback, useEffect, useState } from "react";
import Link from "next/link";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useMarkets } from "@/lib/hooks/useMarkets";
import { useExchangeStore } from "@/lib/store";
import { formatAtoms, formatWhenTime } from "@/lib/money";
import {
  BOT_KIND_LABEL,
  BOT_STATUS_LABEL,
  HALT_REASON_LABEL,
  botError,
  sessionJson,
  type BotDetail,
  type BotView,
} from "@/lib/bots";
import { cn } from "@/lib/utils";

type Row = BotView & { fees_paid?: string; open_count?: number };
type Control = "pause" | "resume" | "stop";

export function BotList() {
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const { markets, tokens } = useMarkets();
  const [rows, setRows] = useState<Row[] | null>(null);
  const [problem, setProblem] = useState<{ sentence: string; code?: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(async () => {
    const token = client.rest.getSessionToken();
    const list = await sessionJson<{ bots: BotView[] }>("/api/bots", token);
    const details = await Promise.all(
      list.body.bots.map((bot) =>
        sessionJson<BotDetail>(`/api/bots/${encodeURIComponent(bot.id)}`, token)
          .then((detail) => detail.body)
          .catch(() => null)
      )
    );
    setRows(
      list.body.bots.map((bot, index) => ({
        ...bot,
        fees_paid: details[index]?.fees_paid,
        open_count: details[index]?.open_orders.length,
      }))
    );
  }, [client]);

  useEffect(() => {
    if (!isAuthenticated) return;
    let cancelled = false;
    void load().catch((error: unknown) => {
      if (!cancelled) setProblem(botError(error, "Không đọc được danh sách bot."));
    });
    const timer = window.setInterval(() => {
      void load().catch(() => undefined);
    }, 10_000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [isAuthenticated, load]);

  if (!isAuthenticated) {
    return <p className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">Đăng nhập để xem bot.</p>;
  }

  const quoteOf = (marketId: string) => {
    const market = markets.find((item) => item.id === marketId);
    const token = tokens.find((item) => item.ticker === market?.quote_ticker);
    return { ticker: market?.quote_ticker ?? "", decimals: token?.decimals ?? 0 };
  };

  const control = async (id: string, action: Control) => {
    setBusy(`${id}:${action}`);
    setProblem(null);
    try {
      const token = client.rest.getSessionToken();
      const next = await sessionJson<BotDetail>(`/api/bots/${encodeURIComponent(id)}/${action}`, token, {
        method: "POST",
      });
      setRows(
        (current) =>
          current?.map((row) =>
            row.id === id
              ? { ...row, ...next.body, fees_paid: next.body.fees_paid, open_count: next.body.open_orders.length }
              : row
          ) ?? current
      );
    } catch (error) {
      setProblem(botError(error, "Không thực hiện được."));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="space-y-4">
      {problem && (
        <p className="text-sm text-down">
          {problem.sentence} {problem.code && <span className="text-text-dim">{problem.code}</span>}
        </p>
      )}
      {rows === null ? (
        problem ? null : <p className="text-sm text-text-dim">Đang đọc bot.</p>
      ) : rows.length === 0 ? (
        <div className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">
          Chưa có bot nào.{" "}
          <Link href="/bots/new" className="text-brand">
            Tạo bot
          </Link>
        </div>
      ) : (
        <div className="overflow-x-auto rounded-lg border border-line bg-surface">
          <table className="w-full min-w-[56rem] text-sm">
            <thead>
              <tr className="border-b border-line text-left text-xs text-text-dim">
                <th className="px-4 py-2.5 font-normal">Bot</th>
                <th className="px-4 py-2.5 font-normal">Thị trường</th>
                <th className="px-4 py-2.5 font-normal">Trạng thái</th>
                <th className="px-4 py-2.5 text-right font-normal">Vốn khóa đã xác nhận</th>
                <th className="px-4 py-2.5 text-right font-normal">Phí đã trả</th>
                <th className="px-4 py-2.5 text-right font-normal">Lệnh mở</th>
                <th className="px-4 py-2.5 text-right font-normal" />
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {rows.map((row) => {
                const quote = quoteOf(row.market_id);
                const confirmed = row.risk_ack_at && row.max_quote_locked;
                return (
                  <tr key={row.id} className="align-top">
                    <td className="px-4 py-3">
                      <p className="text-text">{BOT_KIND_LABEL[row.kind] ?? row.kind}</p>
                      <p className="mt-0.5 font-mono text-xs text-text-dim">{row.id.slice(0, 8)}</p>
                    </td>
                    <td className="px-4 py-3 text-text">{row.market_id}</td>
                    <td className="px-4 py-3">
                      <StatusBadge status={row.status} />
                      {row.status === "halted" && (
                        <p className="mt-1 text-xs text-down">
                          {HALT_REASON_LABEL[row.halt_reason ?? ""] ?? row.halt_reason ?? "Không rõ lý do"}
                        </p>
                      )}
                      <p className="mt-1 text-xs text-text-dim">{formatWhenTime(row.updated_at)}</p>
                    </td>
                    <td className="num px-4 py-3 text-right text-text">
                      {confirmed ? `${formatAtoms(row.max_quote_locked ?? "0", quote.decimals)} ${quote.ticker}` : "—"}
                    </td>
                    <td className="num px-4 py-3 text-right text-text">
                      {row.fees_paid != null ? `${formatAtoms(row.fees_paid, quote.decimals)} ${quote.ticker}` : "—"}
                    </td>
                    <td className="num px-4 py-3 text-right text-text">{row.open_count ?? "—"}</td>
                    <td className="px-4 py-3">
                      <Controls
                        status={row.status}
                        busy={busy}
                        id={row.id}
                        onControl={(action) => void control(row.id, action)}
                      />
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

function StatusBadge({ status }: { status: string }) {
  return (
    <span
      className={cn(
        "inline-flex rounded px-1.5 py-0.5 text-xs",
        status === "running" && "bg-up/15 text-up",
        status === "paused" && "bg-surface-2 text-text",
        status === "halted" && "bg-down/15 text-down",
        (status === "draft" || status === "stopped") && "bg-surface-2 text-text-dim"
      )}
    >
      {BOT_STATUS_LABEL[status] ?? status}
    </span>
  );
}

function Controls({
  status,
  busy,
  id,
  onControl,
}: {
  status: string;
  busy: string | null;
  id: string;
  onControl: (action: Control) => void;
}) {
  const button = (action: Control, label: string, danger = false) => (
    <button
      key={action}
      type="button"
      disabled={busy !== null}
      className={cn(
        "h-8 rounded-md border border-line px-2.5 text-xs disabled:opacity-50",
        danger ? "text-down" : "text-text hover:bg-surface-2"
      )}
      onClick={() => onControl(action)}
    >
      {busy === `${id}:${action}` ? "Đang gửi" : label}
    </button>
  );

  const buttons =
    status === "running"
      ? [button("pause", "Tạm dừng"), button("stop", "Dừng hẳn", true)]
      : status === "paused"
        ? [button("resume", "Chạy tiếp"), button("stop", "Dừng hẳn", true)]
        : status === "halted"
          ? [button("stop", "Dừng hẳn", true)]
          : [];

  return (
    <div className="flex justify-end gap-2">
      {status === "draft" && (
        <Link
          href={`/bots/new?id=${encodeURIComponent(id)}`}
          className="inline-flex h-8 items-center rounded-md border border-line px-2.5 text-xs text-brand"
        >
          Xác nhận và bật
        </Link>
      )}
      {buttons}
    </div>
  );
}
