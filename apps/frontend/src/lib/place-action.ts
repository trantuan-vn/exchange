import { isForeignParty, marketClosedNote } from "@/lib/labels";

export type PlaceAction =
  | { kind: "login" }
  | { kind: "link"; label: string; note?: string }
  | { kind: "disabled"; label: string; note?: string }
  | { kind: "submit"; label: string };

export function placeAction(input: {
  isAuthenticated: boolean;
  kycGate: "loading" | "ready" | "disabled";
  accountStatus: string | null;
  partyKind: string | null;
  closeOnly: boolean | null;
  marketStatus: string | undefined;
  investorScope: string | undefined;
  side: "buy" | "sell";
  baseTicker: string;
}): PlaceAction {
  const verb = input.side === "buy" ? "Mua" : "Bán";
  const submit = { kind: "submit" as const, label: `${verb} ${input.baseTicker}` };

  if (!input.isAuthenticated) return { kind: "login" };
  if (input.kycGate === "loading") return { kind: "disabled", label: "Đang đọc hồ sơ" };

  if (input.kycGate === "ready") {
    switch (input.accountStatus) {
      case "draft":
        return { kind: "link", label: "Mở hồ sơ để giao dịch" };
      case "in_review":
        return {
          kind: "disabled",
          label: "Đang xét duyệt",
          note: "Bạn sẽ đặt được lệnh khi hồ sơ được duyệt.",
        };
      case "suspended":
        return { kind: "disabled", label: "Bị tạm ngưng", note: "Tài khoản đang bị tạm ngưng." };
      case "closed":
        return { kind: "disabled", label: "Đã đóng", note: "Tài khoản đã đóng." };
      case "restricted":
      case "approved":
        break;
      default:
        return { kind: "disabled", label: "Chưa đọc được hồ sơ", note: "Chưa đọc được trạng thái hồ sơ." };
    }
  }

  if (input.marketStatus && input.marketStatus !== "trading") {
    return {
      kind: "disabled",
      label: "Chưa nhận lệnh",
      note: marketClosedNote(input.marketStatus),
    };
  }

  if (input.investorScope === "foreign_only" && !isForeignParty(input.partyKind)) {
    return {
      kind: "disabled",
      label: "Không đúng diện",
      note: "Cặp này chỉ dành cho nhà đầu tư nước ngoài.",
    };
  }

  if (input.kycGate === "ready" && input.accountStatus === "restricted") {
    if (input.closeOnly === true && input.side === "sell") return submit;
    if (input.closeOnly === true && input.side === "buy") {
      return { kind: "disabled", label: `Mua ${input.baseTicker}`, note: "Chỉ bán để đóng phần đang có." };
    }
    return { kind: "disabled", label: "Bị hạn chế", note: "Tài khoản đang bị hạn chế." };
  }

  return submit;
}
