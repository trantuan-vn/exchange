import type { Market } from "@/lib/types/exchange";

export type MarketStatus = Market["status"];
export type InvestorScope = Market["investor_scope"];

export function marketStatusLabel(status: string): string {
  switch (status) {
    case "trading":
      return "Đang giao dịch";
    case "post_only":
      return "Chỉ đặt maker";
    case "halt":
      return "Tạm ngắt";
    case "withdraw_only":
      return "Chỉ rút";
    case "pending_notice":
      return "Chờ niêm yết";
    case "delisted":
      return "Đã hủy niêm yết";
    default:
      return "Chưa rõ trạng thái";
  }
}

export function marketClosedNote(status: string): string {
  switch (status) {
    case "halt":
      return "Thị trường đang ngắt, chưa nhận lệnh mới.";
    case "post_only":
      return "Thị trường đang chỉ đặt maker, chưa nhận lệnh mới.";
    case "withdraw_only":
      return "Thị trường chỉ còn rút, chưa nhận lệnh mới.";
    case "pending_notice":
      return "Cặp này đang chờ niêm yết, chưa nhận lệnh mới.";
    case "delisted":
      return "Cặp này đã hủy niêm yết.";
    default:
      return "Thị trường chưa nhận lệnh mới.";
  }
}

export function accountSentence(status: string): string {
  switch (status) {
    case "draft":
      return "Hồ sơ chưa được nộp.";
    case "in_review":
      return "Hồ sơ đang được xét duyệt.";
    case "approved":
      return "Hồ sơ đã được duyệt.";
    case "restricted":
      return "Tài khoản đang bị hạn chế.";
    case "suspended":
      return "Tài khoản đang bị tạm ngưng.";
    case "closed":
      return "Tài khoản đã đóng.";
    default:
      return "Chưa đọc được trạng thái hồ sơ.";
  }
}

export function isForeignParty(partyKind: string | null): boolean {
  return partyKind === "foreign_individual" || partyKind === "foreign_organization";
}

const ORDER_ERRORS: Record<string, string> = {
  INSUFFICIENT_BALANCE: "Không đủ số dư.",
  INVALID_PRICE: "Giá không hợp lệ.",
  INVALID_SIZE: "Khối lượng không hợp lệ.",
  INVALID_TICK_SIZE: "Giá không đúng bước giá.",
  INVALID_LOT_SIZE: "Khối lượng không đúng lô.",
  SIZE_BELOW_MINIMUM: "Khối lượng nhỏ hơn mức tối thiểu.",
  MARKET_PROTECTION: "Lệnh vượt trần lệch của sổ.",
  MARKET_NOT_TRADING: "Thị trường đang ngắt, chưa nhận lệnh mới.",
  ACCOUNT_NOT_APPROVED: "Hồ sơ chưa được duyệt.",
  INVESTOR_SCOPE: "Cặp này chỉ dành cho nhà đầu tư nước ngoài.",
  FEE_SCHEDULE_MISSING: "Chưa có biểu phí hiệu lực.",
  UNAUTHENTICATED: "Phiên đã hết. Đăng nhập lại.",
  BAD_SIGNATURE: "Phiên đã hết. Đăng nhập lại.",
  CLIENT_IP_REQUIRED: "Thiếu địa chỉ kết nối.",
  TAX_EXCEEDS_PROCEEDS: "Thuế vượt số tiền nhận.",
  FORBIDDEN: "Không gửi được lệnh này.",
  RISK_LIMIT: "Vượt trần lệnh của tài khoản.",
  PRICE_BAND: "Giá lệch quá biên so với giá tham chiếu.",
  RISK_CAP_MISSING: "Sàn chưa có trần lệnh.",
  RATE_LIMIT: "Gửi lệnh quá nhanh. Thử lại sau.",
};

export function orderError(code: string | undefined, fallback?: string): { sentence: string; code?: string } {
  if (code && ORDER_ERRORS[code]) return { sentence: ORDER_ERRORS[code], code };
  return {
    sentence: fallback && !/^[A-Z0-9_]+$/.test(fallback) ? "Không gửi được lệnh." : "Không gửi được lệnh.",
    code,
  };
}

export const PARTY_KINDS = [
  { value: "vn_individual", label: "Cá nhân Việt Nam" },
  { value: "foreign_individual", label: "Cá nhân nước ngoài" },
  { value: "vn_organization", label: "Tổ chức Việt Nam" },
  { value: "foreign_organization", label: "Tổ chức nước ngoài" },
] as const;

export type PartyKind = (typeof PARTY_KINDS)[number]["value"];

export function partyKindLabel(kind: string | null): string {
  return PARTY_KINDS.find((item) => item.value === kind)?.label ?? "Chưa chọn loại chủ thể";
}

export const DOCUMENT_LABELS: Record<string, string> = {
  id_front: "Mặt trước giấy tờ",
  id_back: "Mặt sau giấy tờ",
  face: "Ảnh khuôn mặt",
  passport: "Hộ chiếu",
  registration: "Giấy đăng ký",
  resolution: "Nghị quyết ủy quyền",
};

export function documentLabel(kind: string): string {
  return DOCUMENT_LABELS[kind] ?? "Giấy tờ";
}
