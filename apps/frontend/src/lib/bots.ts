"use client";

import type { components } from "@exchange/sdk";
import { getApiUrl } from "@/lib/api";

export type BotView = components["schemas"]["BotView"];
export type BotDetail = components["schemas"]["BotDetail"];
export type BacktestResult = components["schemas"]["BacktestResult"];
export type BacktestWindow = components["schemas"]["BacktestWindow"];
export type BacktestRecord = components["schemas"]["BacktestRecord"];

export type BotKind = "grid" | "dca";

export type GridConfigBody = {
  lower_price: string;
  upper_price: string;
  levels: string;
  quote_budget: string;
  spacing: "arithmetic" | "geometric";
};

export type DcaConfigBody = {
  quote_per_slice: string;
  interval_seconds: string;
  max_quote_total: string;
  ceiling_price: string | null;
};

export class SessionApiError extends Error {
  constructor(
    message: string,
    readonly code: string | undefined,
    readonly status: number
  ) {
    super(message);
  }
}

/** Session-authenticated JSON call. Errors keep the server `code` so the screen can show it. */
export async function sessionJson<T>(
  path: string,
  token: string | null,
  init?: RequestInit
): Promise<{ status: number; body: T }> {
  const headers = new Headers(init?.headers);
  if (init?.body) headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const response = await fetch(`${getApiUrl()}${path}`, { ...init, headers });
  const payload = (await response.json().catch(() => null)) as unknown;
  if (!response.ok) {
    const error = payload && typeof payload === "object" ? (payload as { error?: string; code?: string }) : {};
    throw new SessionApiError(error.error || "Request failed", error.code, response.status);
  }
  return { status: response.status, body: payload as T };
}

const BOT_ERRORS: Record<string, string> = {
  INVALID_PARAMETER: "Cấu hình không hợp lệ.",
  RISK_ACK: "Số vốn khóa đã đổi. Tạo lại bản nháp để xem số mới.",
  BOT_HALTED: "Bot hoặc cờ bot của sàn đang tắt.",
  BOT_NOT_FOUND: "Không có bot này.",
  DAILY_LOSS: "Lỗ trong ngày đã chạm trần.",
  CANDLES_GAP: "Thiếu nến trong khoảng đã chọn.",
  RISK_LIMIT: "Vượt trần lệnh.",
  RISK_CAP_MISSING: "Sàn chưa có trần lệnh.",
  PRICE_BAND: "Giá lệch quá biên cho phép.",
  FEE_SCHEDULE_MISSING: "Chưa có biểu phí hiệu lực.",
  MARKET_NOT_TRADING: "Thị trường đang ngắt, chưa nhận lệnh mới.",
  INSUFFICIENT_BALANCE: "Không đủ số dư.",
  UNAUTHENTICATED: "Phiên đã hết. Đăng nhập lại.",
};

/** `detail` carries the server's reason for `INVALID_PARAMETER`, which only the server can name. */
export function botError(error: unknown, fallback: string): { sentence: string; code?: string; detail?: string } {
  const code = error instanceof SessionApiError ? error.code : undefined;
  const detail =
    code === "INVALID_PARAMETER" && error instanceof Error
      ? error.message.replace(/^Invalid parameter:\s*/i, "")
      : undefined;
  if (code && BOT_ERRORS[code]) return { sentence: BOT_ERRORS[code], code, detail };
  return { sentence: fallback, code, detail };
}

export const BOT_STATUS_LABEL: Record<string, string> = {
  draft: "Nháp",
  running: "Đang chạy",
  paused: "Tạm dừng",
  halted: "Bị ngắt",
  stopped: "Đã dừng",
};

export const HALT_REASON_LABEL: Record<string, string> = {
  daily_loss: "Lỗ trong ngày chạm trần",
  venue: "Sàn tắt bot của khách",
};

export const BOT_KIND_LABEL: Record<string, string> = {
  grid: "Lưới (grid)",
  dca: "Mua định kỳ (DCA)",
};
