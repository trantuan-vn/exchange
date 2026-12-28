"use client";

import type { components } from "@exchange/sdk";
import { getApiUrl } from "@/lib/api";
import { useUiStore, type Locale } from "@/lib/ui-store";

type Copy = { vi: string; en: string };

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

const BOT_ERRORS: Record<string, Copy> = {
  INVALID_PARAMETER: { vi: "Cấu hình không hợp lệ.", en: "The configuration is not valid." },
  RISK_ACK: {
    vi: "Số vốn khóa đã đổi. Tạo lại bản nháp để xem số mới.",
    en: "The locked amount changed. Create the draft again to see the new figure.",
  },
  BOT_HALTED: { vi: "Bot hoặc cờ bot của sàn đang tắt.", en: "This bot, or customer bots on the venue, is off." },
  BOT_NOT_FOUND: { vi: "Không có bot này.", en: "This bot does not exist." },
  DAILY_LOSS: { vi: "Lỗ trong ngày đã chạm trần.", en: "Today's loss has reached the limit." },
  CANDLES_GAP: { vi: "Thiếu nến trong khoảng đã chọn.", en: "Candles are missing in the selected range." },
  RISK_LIMIT: { vi: "Vượt trần lệnh.", en: "This exceeds the order limit." },
  RISK_CAP_MISSING: { vi: "Sàn chưa có trần lệnh.", en: "The venue has no order limit yet." },
  PRICE_BAND: { vi: "Giá lệch quá biên cho phép.", en: "The price is outside the allowed band." },
  FEE_SCHEDULE_MISSING: { vi: "Chưa có biểu phí hiệu lực.", en: "No fee schedule is in effect." },
  MARKET_NOT_TRADING: {
    vi: "Thị trường đang ngắt, chưa nhận lệnh mới.",
    en: "The market is halted and is not taking new orders.",
  },
  INSUFFICIENT_BALANCE: { vi: "Không đủ số dư.", en: "The balance is not enough." },
  UNAUTHENTICATED: { vi: "Phiên đã hết. Đăng nhập lại.", en: "The session expired. Log in again." },
};

const FIELD_LABEL: Record<string, Copy> = {
  lower_price: { vi: "giá dưới", en: "the lower price" },
  upper_price: { vi: "giá trên", en: "the upper price" },
  levels: { vi: "số mức", en: "the number of levels" },
  quote_budget: { vi: "ngân sách", en: "the budget" },
  spacing: { vi: "khoảng cách mức", en: "the level spacing" },
  quote_per_slice: { vi: "mỗi lát", en: "the amount per slice" },
  interval_seconds: { vi: "khoảng cách giữa các lát", en: "the slice interval" },
  max_quote_total: { vi: "tổng tối đa", en: "the maximum total" },
  ceiling_price: { vi: "giá mua tối đa", en: "the maximum buy price" },
  market_id: { vi: "thị trường", en: "the market" },
  kind: { vi: "loại bot", en: "the bot kind" },
  config: { vi: "cấu hình", en: "the configuration" },
  from: { vi: "ngày bắt đầu", en: "the start date" },
  oos_from: { vi: "mốc ngoài mẫu", en: "the out-of-sample date" },
  to: { vi: "ngày kết thúc", en: "the end date" },
  slippage_bps: { vi: "trượt giá", en: "slippage" },
};

const INVALID_REASONS: Record<string, Copy> = {
  "spacing must be arithmetic or geometric": {
    vi: "Khoảng cách mức phải là đều theo giá hoặc đều theo tỷ lệ.",
    en: "Level spacing must be even by price or even by ratio.",
  },
  "levels must be from 2 to 100": {
    vi: "Số mức phải từ 2 đến 100.",
    en: "The number of levels must be from 2 to 100.",
  },
  "quote_budget must be positive": { vi: "Ngân sách phải lớn hơn 0.", en: "The budget must be greater than 0." },
  "market tick and lot must be positive": {
    vi: "Thị trường chưa có bước giá hoặc lô hợp lệ.",
    en: "The market does not have a valid tick or lot.",
  },
  "lower_price must be below upper_price": {
    vi: "Giá dưới phải nhỏ hơn giá trên.",
    en: "The lower price must be below the upper price.",
  },
  "grid prices must match the tick": {
    vi: "Giá dưới và giá trên phải khớp bước giá của thị trường.",
    en: "The lower and upper prices must match the market tick.",
  },
  "no grid level is below the reference price": {
    vi: "Không có mức nào dưới giá hiện tại, nên lưới chưa mua được. Hạ giá dưới hoặc chờ giá lên.",
    en: "No grid level is below the current price, so the grid cannot buy. Lower the bottom price or wait for the market to rise.",
  },
  "quote_budget does not cover a buy level": {
    vi: "Ngân sách không đủ cho một mức mua. Tăng ngân sách.",
    en: "The budget does not cover one buy level. Increase the budget.",
  },
  "a grid buy is below the minimum size or off the lot": {
    vi: "Mỗi lệnh mua lưới nhỏ hơn khối lượng tối thiểu hoặc không khớp lô. Tăng ngân sách hoặc giảm số mức.",
    en: "Each grid buy is below the minimum size or off the lot. Increase the budget or use fewer levels.",
  },
  "quote lock overflow": {
    vi: "Số vốn khóa vượt quá giới hạn tính toán.",
    en: "The locked amount is too large to calculate.",
  },
  "tick span overflow": {
    vi: "Khoảng giá lưới quá lớn để tính mức.",
    en: "The grid price span is too large to place levels.",
  },
  "arithmetic grid does not land on ticks": {
    vi: "Khoảng giá không chia hết cho số khoảng mức theo bước giá. Chỉnh giá dưới, giá trên hoặc số mức.",
    en: "The price range does not divide evenly across the levels on the tick. Adjust the lower price, upper price, or level count.",
  },
  "grid price overflow": {
    vi: "Giá mức lưới vượt quá giới hạn tính toán.",
    en: "A grid level price is too large to calculate.",
  },
  "grid prices collapsed": {
    vi: "Các mức lưới trùng nhau sau khi khớp bước giá. Nới khoảng giá hoặc giảm số mức.",
    en: "Grid levels collapse onto the same tick. Widen the price range or use fewer levels.",
  },
  "geometric grid prices collide after the tick": {
    vi: "Các mức theo tỷ lệ trùng nhau sau khi khớp bước giá. Nới khoảng giá hoặc giảm số mức.",
    en: "Geometric levels land on the same tick. Widen the price range or use fewer levels.",
  },
  "geometric grid price is above the upper bound": {
    vi: "Một mức theo tỷ lệ vượt giá trên sau khi khớp bước giá. Hạ số mức hoặc chỉnh giá trên.",
    en: "A geometric level sits above the upper price after the tick. Lower the level count or raise the upper price.",
  },
  "price is zero": { vi: "Giá mức phải lớn hơn 0.", en: "A level price must be greater than 0." },
  "base decimals overflow": {
    vi: "Số thập phân của tài sản cơ sở không dùng được cho lưới này.",
    en: "The base asset decimals cannot be used for this grid.",
  },
  "size overflow": {
    vi: "Khối lượng lệnh vượt quá giới hạn tính toán.",
    en: "The order size is too large to calculate.",
  },
  "tick is zero": { vi: "Bước giá của thị trường không hợp lệ.", en: "The market tick is not valid." },
  "tick round overflow": {
    vi: "Không làm tròn được giá về bước giá.",
    en: "A price could not be rounded to the tick.",
  },
  "geometric step is zero": {
    vi: "Bước giá theo tỷ lệ bằng 0. Nới khoảng giá.",
    en: "The geometric step is zero. Widen the price range.",
  },
  "quote_per_slice must be positive": {
    vi: "Mỗi lát phải lớn hơn 0.",
    en: "The amount per slice must be greater than 0.",
  },
  "interval_seconds must be at least 3600": {
    vi: "Mỗi lát phải cách nhau ít nhất 1 giờ.",
    en: "Slices must be at least 1 hour apart.",
  },
  "max_quote_total must be a multiple of quote_per_slice": {
    vi: "Tổng tối đa phải là bội của mỗi lát.",
    en: "The maximum total must be a multiple of the amount per slice.",
  },
  "too many slices": { vi: "Số lát vượt quá giới hạn.", en: "There are too many slices." },
  "market and reference price must be positive": {
    vi: "Thị trường chưa có giá tham chiếu hợp lệ.",
    en: "The market does not have a valid reference price.",
  },
  "ceiling_price must match the tick": {
    vi: "Giá mua tối đa phải khớp bước giá của thị trường.",
    en: "The maximum buy price must match the market tick.",
  },
  "slice price must match the tick": {
    vi: "Giá đặt lát phải khớp bước giá của thị trường.",
    en: "The slice price must match the market tick.",
  },
  "a DCA slice is below the minimum size or off the lot": {
    vi: "Mỗi lát nhỏ hơn khối lượng tối thiểu hoặc không khớp lô. Tăng số quote mỗi lát.",
    en: "Each DCA slice is below the minimum size or off the lot. Increase the amount per slice.",
  },
  "no reference price": {
    vi: "Thị trường chưa có giá khớp gần nhất, chưa tạo được bot.",
    en: "The market has no last trade price, so a bot cannot be created yet.",
  },
  "kind must be grid or dca": {
    vi: "Loại bot phải là lưới hoặc mua định kỳ.",
    en: "The bot kind must be grid or DCA.",
  },
  "bot is not a draft": { vi: "Bot này không còn là bản nháp.", en: "This bot is no longer a draft." },
  "bot kind is invalid": { vi: "Loại bot không hợp lệ.", en: "The bot kind is not valid." },
  "bot is not running": { vi: "Bot này không đang chạy.", en: "This bot is not running." },
  "bot is not paused": { vi: "Bot này không đang tạm dừng.", en: "This bot is not paused." },
  "bot is stopped": { vi: "Bot này đã dừng.", en: "This bot is already stopped." },
  "bot cannot be stopped": {
    vi: "Bot này không dừng được ở trạng thái hiện tại.",
    en: "This bot cannot be stopped in its current state.",
  },
  "open buy has no command": { vi: "Lệnh mua đang mở thiếu mã lệnh.", en: "An open buy is missing its command." },
  "open sell has no command": { vi: "Lệnh bán đang mở thiếu mã lệnh.", en: "An open sell is missing its command." },
  "armed size": { vi: "Khối lượng đã khóa không đọc được.", en: "The armed size could not be read." },
  quote_each: { vi: "Ngân sách mỗi mức không đọc được.", en: "The amount per level could not be read." },
  "grid buy size is missing": { vi: "Thiếu khối lượng lệnh mua lưới.", en: "A grid buy size is missing." },
  "paused price": { vi: "Giá lệnh khi tạm dừng không đọc được.", en: "A paused order price could not be read." },
  "paused size": { vi: "Khối lượng lệnh khi tạm dừng không đọc được.", en: "A paused order size could not be read." },
  "order id": { vi: "Mã lệnh của bot không hợp lệ.", en: "A bot order id is not valid." },
  "backtest result": { vi: "Không ghi được kết quả backtest.", en: "The backtest result could not be stored." },
  "stored backtest result": {
    vi: "Kết quả backtest đã lưu không đọc được.",
    en: "The stored backtest result could not be read.",
  },
  "no candle before from": {
    vi: "Cần ít nhất một nến trước ngày bắt đầu.",
    en: "At least one candle is required before the start date.",
  },
  "backtest worker stopped": { vi: "Backtest bị dừng giữa chừng.", en: "The backtest stopped before it finished." },
  "fee overflow": { vi: "Phí vượt quá giới hạn tính toán.", en: "The fee is too large to calculate." },
  "slippage overflow": { vi: "Trượt giá vượt quá giới hạn tính toán.", en: "Slippage is too large to calculate." },
  "quote underflow": { vi: "Số quote trong backtest không đủ.", en: "The backtest ran out of quote." },
  "base overflow": {
    vi: "Số tài sản cơ sở vượt quá giới hạn tính toán.",
    en: "The base amount is too large to calculate.",
  },
  "quote overflow": { vi: "Số quote vượt quá giới hạn tính toán.", en: "The quote amount is too large to calculate." },
  "sold more base than the bot bought": {
    vi: "Backtest bán nhiều hơn số tài sản cơ sở bot đã mua.",
    en: "The backtest sold more base than the bot bought.",
  },
  "equity overflow": {
    vi: "Giá trị tài khoản trong backtest vượt quá giới hạn tính toán.",
    en: "Backtest equity is too large to calculate.",
  },
  "amount exceeds i128": {
    vi: "Một số trong backtest vượt quá giới hạn tính toán.",
    en: "A backtest amount is too large to calculate.",
  },
  "no candle before oos_from": {
    vi: "Cần ít nhất một nến trước mốc ngoài mẫu.",
    en: "At least one candle is required before the out-of-sample date.",
  },
  "range does not cover a candle": {
    vi: "Khoảng đã chọn không phủ được nến nào.",
    en: "The selected range does not cover a candle.",
  },
  "no candle before the window": {
    vi: "Cần ít nhất một nến trước khoảng backtest.",
    en: "At least one candle is required before the backtest window.",
  },
  "market_id is required": { vi: "Cần chọn thị trường.", en: "A market is required." },
  "config must be an object": { vi: "Cấu hình bot không đúng dạng.", en: "The bot configuration must be an object." },
  "time must be non-negative": { vi: "Ngày không được âm.", en: "Dates cannot be negative." },
  "from must be before oos_from and oos_from before to": {
    vi: "Ngày phải theo thứ tự: bắt đầu, mốc ngoài mẫu, kết thúc.",
    en: "Dates must be in order: start, out-of-sample, end.",
  },
  "range is invalid": { vi: "Khoảng ngày không hợp lệ.", en: "The date range is not valid." },
  "range is longer than 366 days": {
    vi: "Khoảng backtest tối đa 366 ngày.",
    en: "The backtest range is at most 366 days.",
  },
  "slippage_bps is invalid": { vi: "Trượt giá không hợp lệ.", en: "Slippage is not valid." },
  "slippage_bps is at most 100": { vi: "Trượt giá tối đa 100 bps.", en: "Slippage is at most 100 bps." },
  "time is out of range": { vi: "Ngày nằm ngoài khoảng dùng được.", en: "A date is out of range." },
  "backtest body is not JSON": {
    vi: "Yêu cầu backtest không đúng dạng.",
    en: "The backtest request is not valid JSON.",
  },
};

function fieldLabel(field: string, locale: Locale): string {
  return FIELD_LABEL[field]?.[locale] ?? field;
}

function sentenceCase(value: string): string {
  const first = value[0];
  return first ? first.toUpperCase() + value.slice(1) : value;
}

/** Turn the server's INVALID_PARAMETER reason into the active locale. Unknown reasons stay on the generic sentence. */
function localizeInvalidReason(reason: string, locale: Locale): string | undefined {
  const exact = INVALID_REASONS[reason]?.[locale];
  if (exact) return exact;

  const required = reason.match(/^(.+) is required$/)?.[1];
  if (required) {
    const label = fieldLabel(required, locale);
    return locale === "vi" ? `Thiếu ${label}.` : `${sentenceCase(label)} is required.`;
  }

  const integer = reason.match(/^(.+) must be an integer string$/)?.[1];
  if (integer) {
    const label = fieldLabel(integer, locale);
    return locale === "vi"
      ? `${sentenceCase(label)} phải là số nguyên.`
      : `${sentenceCase(label)} must be a whole number.`;
  }

  const range = reason.match(/^(.+) is out of range$/)?.[1];
  if (range) {
    const label = fieldLabel(range, locale);
    return locale === "vi"
      ? `${sentenceCase(label)} nằm ngoài khoảng dùng được.`
      : `${sentenceCase(label)} is out of range.`;
  }

  const unix = reason.match(/^(.+) must be a unix second$/)?.[1];
  if (unix) {
    const label = fieldLabel(unix, locale);
    return locale === "vi"
      ? `${sentenceCase(label)} phải là thời điểm hợp lệ.`
      : `${sentenceCase(label)} must be a valid time.`;
  }

  return undefined;
}

/** Map a bot API error to one sentence in the active locale. */
export function botError(error: unknown, fallback: string): { sentence: string } {
  const locale = useUiStore.getState().locale;
  const code = error instanceof SessionApiError ? error.code : undefined;
  if (code === "INVALID_PARAMETER" && error instanceof Error) {
    const reason = error.message.replace(/^Invalid parameter:\s*/i, "").trim();
    return {
      sentence: localizeInvalidReason(reason, locale) ?? BOT_ERRORS.INVALID_PARAMETER?.[locale] ?? fallback,
    };
  }
  if (code && BOT_ERRORS[code]) return { sentence: BOT_ERRORS[code][locale] };
  return { sentence: fallback };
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
