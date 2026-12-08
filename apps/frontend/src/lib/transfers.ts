"use client";

import { useCallback, useEffect, useState } from "react";
import { ApiError, type Deposit, type Withdrawal } from "@exchange/sdk";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";

export const VND = "VND";

const DEPOSIT_STATUS: Record<string, string> = {
  review: "Đang đối chiếu",
  seen: "Đã thấy, chờ đủ xác nhận",
  held: "Tạm giữ, chưa ghi có",
  credited: "Đã ghi có",
  reversed: "Đã đảo",
};

export function depositStatusLabel(status: string): string {
  return DEPOSIT_STATUS[status] ?? "Chưa rõ trạng thái";
}

const WITHDRAWAL_STATUS: Record<string, string> = {
  requested: "Đã khóa số dư",
  awaiting_approval: "Chờ duyệt",
  needs_liquidity: "Chờ duyệt",
  needs_cold: "Chờ duyệt",
  approved: "Đã duyệt, chờ phát",
  signed: "Đang phát",
  broadcast: "Đã phát, chờ đủ xác nhận",
  final: "Hoàn tất",
  dead: "Giao dịch không còn trên chuỗi, số dư vẫn khóa",
  cancelled: "Đã hủy, đã mở khóa",
  rejected: "Từ chối, đã mở khóa",
};

export function withdrawalStatusLabel(status: string): string {
  return WITHDRAWAL_STATUS[status] ?? "Chưa rõ trạng thái";
}

/** Statuses from which the owner may still cancel (spec C 8.1). */
export const CANCELLABLE = new Set(["requested", "awaiting_approval", "needs_liquidity", "approved"]);

export type StepState = "done" | "current" | "todo" | "failed";

/** Timeline of one withdrawal. No staff identity is ever part of it. */
export function withdrawalSteps(status: string, fiat: boolean): { label: string; state: StepState }[] {
  const labels = fiat
    ? ["Đã khóa", "Chờ duyệt", "Đã gửi lệnh chi", "Hoàn tất"]
    : ["Đã khóa", "Chờ duyệt", "Đã phát", "Đủ xác nhận", "Hoàn tất"];
  if (status === "cancelled" || status === "rejected") {
    return [
      { label: "Đã khóa", state: "done" },
      { label: status === "cancelled" ? "Đã hủy" : "Từ chối", state: "failed" },
      { label: "Đã mở khóa", state: "done" },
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

const TRANSFER_ERRORS: Record<string, string> = {
  CUSTODY_DISABLED: "Tài sản này chưa mở nạp và rút.",
  CUSTODY_INCOMPLETE: "Cổng lưu ký chưa cấu hình đủ.",
  CUSTODY_ASSET: "Tài sản này dùng lưu ký, không cấp số thử.",
  FIAT_DISABLED: "Cổng VND chưa bật trên sàn này.",
  FIAT_INCOMPLETE: "Cổng VND chưa cấu hình đủ.",
  RECON_HALT: "Rút tài sản này đang tạm ngắt để đối soát. Số dư của bạn không đổi.",
  BENEFICIARY_REQUIRED: "Cần đủ họ tên và địa chỉ người thụ hưởng, và đích phải trùng.",
  ADDRESS_INVALID: "Đích không hợp lệ hoặc chưa liên kết.",
  ADDRESS_BLOCKED: "Không rút về địa chỉ lưu ký của sàn.",
  LIMIT_EXCEEDED: "Vượt hạn mức rút của tài khoản.",
  PURPOSE_REQUIRED: "Cần mục đích chuyển, từ 1 đến 140 ký tự.",
  BANK_NAME_MISMATCH: "Tên chủ tài khoản không khớp hồ sơ đã duyệt.",
  DEDICATED_ACCOUNT_INVALID: "Tài khoản chuyên dùng trên hồ sơ không hợp lệ.",
  WITHDRAWAL_SIGNED: "Yêu cầu đã ký, không hủy được nữa.",
  COLD_REQUIRED: "Số tiền này cần ví lạnh, chưa xử lý được.",
  NO_VND_PRICE: "Chưa có giá VND cho tài sản này, nên cần thông tin người thụ hưởng.",
  INSUFFICIENT_BALANCE: "Không đủ số dư khả dụng.",
  INVALID_AMOUNT: "Số lượng không hợp lệ hoặc nhỏ hơn mức rút tối thiểu.",
  INVALID_PARAMETER: "Thông tin chưa đúng mẫu.",
  ACCOUNT_NOT_APPROVED: "Hồ sơ chưa được duyệt.",
  COMMAND_CONFLICT: "Yêu cầu trùng mã lệnh. Thử lại.",
  CLIENT_IP_REQUIRED: "Thiếu địa chỉ kết nối.",
  UNAUTHENTICATED: "Phiên đã hết. Đăng nhập lại.",
  BAD_SIGNATURE: "Phiên đã hết. Đăng nhập lại.",
  FORBIDDEN: "Không thực hiện được yêu cầu này.",
};

export function transferError(error: unknown, fallback = "Không thực hiện được yêu cầu."): { sentence: string; code?: string } {
  const code = error instanceof ApiError ? error.code : undefined;
  if (code && TRANSFER_ERRORS[code]) return { sentence: TRANSFER_ERRORS[code], code };
  return { sentence: fallback, code };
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
              error: failed ? transferError(failed.reason, "Không đọc được lịch sử chuyển.").sentence : null,
            };
          });
        }
      ),
    [client, accountId]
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
