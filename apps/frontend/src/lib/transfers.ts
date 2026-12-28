"use client";

import { useCallback, useEffect, useState } from "react";
import { ApiError, type Deposit, type Withdrawal } from "@exchange/sdk";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { translate } from "@/lib/i18n";
import { useExchangeStore } from "@/lib/store";
import { useUiStore, type Locale } from "@/lib/ui-store";

export const VND = "VND";

type Copy = Record<Locale, string>;

function pick(map: Record<string, Copy>, status: string, fallback: Copy): string {
  const locale = useUiStore.getState().locale;
  return map[status]?.[locale] ?? fallback[locale];
}

const UNKNOWN_STATUS: Copy = { vi: "Chưa rõ trạng thái", en: "Unknown status" };

const DEPOSIT_STATUS: Record<string, Copy> = {
  review: { vi: "Đang đối chiếu", en: "Under review" },
  seen: { vi: "Đã thấy, chờ đủ xác nhận", en: "Seen, waiting for confirmations" },
  held: { vi: "Tạm giữ, chưa ghi có", en: "Held, not credited yet" },
  credited: { vi: "Đã ghi có", en: "Credited" },
  reversed: { vi: "Đã đảo", en: "Reversed" },
};

export function depositStatusLabel(status: string): string {
  return pick(DEPOSIT_STATUS, status, UNKNOWN_STATUS);
}

const WITHDRAWAL_STATUS: Record<string, Copy> = {
  requested: { vi: "Đã khóa số dư", en: "Balance locked" },
  awaiting_approval: { vi: "Chờ duyệt", en: "Awaiting approval" },
  needs_liquidity: { vi: "Chờ duyệt", en: "Awaiting approval" },
  needs_cold: { vi: "Chờ duyệt", en: "Awaiting approval" },
  approved: { vi: "Đã duyệt, chờ phát", en: "Approved, waiting to broadcast" },
  signed: { vi: "Đang phát", en: "Broadcasting" },
  broadcast: { vi: "Đã phát, chờ đủ xác nhận", en: "Broadcast, waiting for confirmations" },
  final: { vi: "Hoàn tất", en: "Final" },
  dead: {
    vi: "Giao dịch không còn trên chuỗi, số dư vẫn khóa",
    en: "The transaction left the chain. The balance stays locked.",
  },
  cancelled: { vi: "Đã hủy, đã mở khóa", en: "Cancelled, unlocked" },
  rejected: { vi: "Từ chối, đã mở khóa", en: "Rejected, unlocked" },
};

export function withdrawalStatusLabel(status: string): string {
  return pick(WITHDRAWAL_STATUS, status, UNKNOWN_STATUS);
}

/** Statuses from which the owner may still cancel (spec C 8.1). */
export const CANCELLABLE = new Set(["requested", "awaiting_approval", "needs_liquidity", "approved"]);

export type StepState = "done" | "current" | "todo" | "failed";

const STEP = {
  locked: { vi: "Đã khóa", en: "Locked" },
  approval: { vi: "Chờ duyệt", en: "Awaiting approval" },
  payout: { vi: "Đã gửi lệnh chi", en: "Payout sent" },
  broadcast: { vi: "Đã phát", en: "Broadcast" },
  confirmed: { vi: "Đủ xác nhận", en: "Confirmed" },
  final: { vi: "Hoàn tất", en: "Final" },
  cancelled: { vi: "Đã hủy", en: "Cancelled" },
  rejected: { vi: "Từ chối", en: "Rejected" },
  unlocked: { vi: "Đã mở khóa", en: "Unlocked" },
} as const;

function stepLabel(key: keyof typeof STEP): string {
  return STEP[key][useUiStore.getState().locale];
}

/** Timeline of one withdrawal. No staff identity is ever part of it. */
export function withdrawalSteps(status: string, fiat: boolean): { label: string; state: StepState }[] {
  const labels = fiat
    ? [stepLabel("locked"), stepLabel("approval"), stepLabel("payout"), stepLabel("final")]
    : [stepLabel("locked"), stepLabel("approval"), stepLabel("broadcast"), stepLabel("confirmed"), stepLabel("final")];
  if (status === "cancelled" || status === "rejected") {
    return [
      { label: stepLabel("locked"), state: "done" },
      { label: status === "cancelled" ? stepLabel("cancelled") : stepLabel("rejected"), state: "failed" },
      { label: stepLabel("unlocked"), state: "done" },
    ];
  }
  const reached: Record<string, number> = {
    requested: 1,
    awaiting_approval: 1,
    needs_liquidity: 1,
    needs_cold: 1,
    approved: 2,
    signed: 2,
    broadcast: 3,
    dead: 3,
    final: labels.length,
  };
  const done = Math.min(reached[status] ?? 0, labels.length);
  return labels.map((label, index) => {
    if (index < done) return { label, state: "done" as const };
    if (index === done) return { label, state: status === "dead" ? ("failed" as const) : ("current" as const) };
    return { label, state: "todo" as const };
  });
}

const TRANSFER_ERRORS: Record<string, Copy> = {
  CUSTODY_DISABLED: {
    vi: "Tài sản này chưa mở nạp và rút.",
    en: "Deposits and withdrawals are closed for this asset.",
  },
  CUSTODY_INCOMPLETE: { vi: "Cổng lưu ký chưa cấu hình đủ.", en: "Custody is not fully configured." },
  CUSTODY_ASSET: {
    vi: "Tài sản này dùng lưu ký, không cấp số thử.",
    en: "This asset uses custody, so test funds are closed.",
  },
  FIAT_DISABLED: { vi: "Cổng VND chưa bật trên sàn này.", en: "The VND gateway is off on this venue." },
  FIAT_INCOMPLETE: { vi: "Cổng VND chưa cấu hình đủ.", en: "The VND gateway is not fully configured." },
  RECON_HALT: {
    vi: "Rút tài sản này đang tạm ngắt để đối soát. Số dư của bạn không đổi.",
    en: "Withdrawals of this asset are paused for reconciliation. Your balance is unchanged.",
  },
  BENEFICIARY_REQUIRED: {
    vi: "Cần đủ họ tên và địa chỉ người thụ hưởng, và đích phải trùng.",
    en: "Beneficiary name and address are required, and they must match the destination.",
  },
  ADDRESS_INVALID: { vi: "Đích không hợp lệ hoặc chưa liên kết.", en: "The destination is invalid or not linked." },
  ADDRESS_BLOCKED: {
    vi: "Không rút về địa chỉ lưu ký của sàn.",
    en: "Withdrawals cannot go to a venue custody address.",
  },
  LIMIT_EXCEEDED: { vi: "Vượt hạn mức rút của tài khoản.", en: "This exceeds the account withdrawal limit." },
  PURPOSE_REQUIRED: {
    vi: "Cần mục đích chuyển, từ 1 đến 140 ký tự.",
    en: "A transfer purpose of 1 to 140 characters is required.",
  },
  BANK_NAME_MISMATCH: {
    vi: "Tên chủ tài khoản không khớp hồ sơ đã duyệt.",
    en: "The account holder name does not match the approved profile.",
  },
  DEDICATED_ACCOUNT_INVALID: {
    vi: "Tài khoản chuyên dùng trên hồ sơ không hợp lệ.",
    en: "The dedicated account on the profile is invalid.",
  },
  WITHDRAWAL_SIGNED: {
    vi: "Yêu cầu đã ký, không hủy được nữa.",
    en: "The request is already signed and cannot be cancelled.",
  },
  COLD_REQUIRED: {
    vi: "Số tiền này cần ví lạnh, chưa xử lý được.",
    en: "This amount needs a cold wallet and cannot be processed yet.",
  },
  NO_VND_PRICE: {
    vi: "Chưa có giá VND cho tài sản này, nên cần thông tin người thụ hưởng.",
    en: "This asset has no VND price, so beneficiary details are required.",
  },
  INSUFFICIENT_BALANCE: { vi: "Không đủ số dư khả dụng.", en: "Available balance is not enough." },
  INVALID_AMOUNT: {
    vi: "Số lượng không hợp lệ hoặc nhỏ hơn mức rút tối thiểu.",
    en: "The amount is invalid or below the minimum withdrawal.",
  },
  INVALID_PARAMETER: { vi: "Thông tin chưa đúng mẫu.", en: "The details do not match the required format." },
  ACCOUNT_NOT_APPROVED: { vi: "Hồ sơ chưa được duyệt.", en: "The profile is not approved yet." },
  COMMAND_CONFLICT: { vi: "Yêu cầu trùng mã lệnh. Thử lại.", en: "This command id was reused. Try again." },
  CLIENT_IP_REQUIRED: { vi: "Thiếu địa chỉ kết nối.", en: "The connection address is missing." },
  UNAUTHENTICATED: { vi: "Phiên đã hết. Đăng nhập lại.", en: "The session expired. Log in again." },
  BAD_SIGNATURE: { vi: "Phiên đã hết. Đăng nhập lại.", en: "The session expired. Log in again." },
  FORBIDDEN: { vi: "Không thực hiện được yêu cầu này.", en: "This request is not allowed." },
};

export function transferError(error: unknown, fallback?: string): { sentence: string; code?: string } {
  const locale = useUiStore.getState().locale;
  const code = error instanceof ApiError ? error.code : undefined;
  if (code && TRANSFER_ERRORS[code]) return { sentence: TRANSFER_ERRORS[code][locale], code };
  return { sentence: fallback ?? translate(locale, "transfer.failed"), code };
}

export function errorCode(error: unknown): string | undefined {
  return error instanceof ApiError ? error.code : undefined;
}

/**
 * Deposits and withdrawals of the signed-in account. Reloads on every `transfer`
 * message, since that message carries only the changed row's status.
 */
export function useTransfers(enabled = true) {
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const accountId = useExchangeStore((state) => state.accountId);
  const locale = useUiStore((state) => state.locale);
  const active = isAuthenticated && enabled;
  const [state, setState] = useState<{
    owner: string | null;
    deposits: Deposit[];
    withdrawals: Withdrawal[];
    error: string | null;
  } | null>(null);

  const reload = useCallback(
    (): Promise<void> =>
      Promise.allSettled([client.rest.getDeposits(), client.rest.getWithdrawals()]).then(
        ([nextDeposits, nextWithdrawals]) => {
          const failed = [nextDeposits, nextWithdrawals].find((result) => result.status === "rejected");
          setState((prev) => {
            const same = prev?.owner === accountId;
            return {
              owner: accountId,
              deposits: nextDeposits.status === "fulfilled" ? nextDeposits.value : same ? prev.deposits : [],
              withdrawals:
                nextWithdrawals.status === "fulfilled" ? nextWithdrawals.value : same ? prev.withdrawals : [],
              error: failed ? transferError(failed.reason, translate(locale, "transfer.historyFailed")).sentence : null,
            };
          });
        }
      ),
    [client, accountId, locale]
  );

  useEffect(() => {
    if (!active) return;
    void reload();
    return client.onTransfer(() => {
      void reload();
    });
  }, [client, active, reload]);

  const current = active && state?.owner === accountId ? state : null;
  return {
    deposits: current?.deposits ?? EMPTY_DEPOSITS,
    withdrawals: current?.withdrawals ?? EMPTY_WITHDRAWALS,
    loaded: current !== null,
    error: current?.error ?? null,
    reload,
  };
}

const EMPTY_DEPOSITS: Deposit[] = [];
const EMPTY_WITHDRAWALS: Withdrawal[] = [];
