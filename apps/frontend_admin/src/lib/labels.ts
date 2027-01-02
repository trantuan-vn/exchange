import { isKey, type Key, type Locale } from "@/lib/i18n";

export function statusKey(code: string | null | undefined): Key | null {
  if (!code) return null;
  const key = `status.${code}`;
  return isKey(key) ? key : null;
}

export function statusTone(code: string | null | undefined): "ok" | "warn" | "danger" | "neutral" {
  switch (code) {
    case "clear":
    case "approved":
    case "trading":
    case "issued":
    case "final":
    case "resolved":
    case "signed":
    case "broadcast":
      return "ok";
    case "halt":
    case "hit_sanctions":
    case "rejected":
    case "dead":
    case "delisted":
    case "suspended":
    case "cancelled":
      return "danger";
    case "hit_pep":
    case "inconclusive":
    case "pending_notice":
    case "awaiting_approval":
    case "in_review":
    case "needs_cold":
    case "needs_liquidity":
    case "restricted":
    case "in_dossier":
    case "assigned":
    case "open":
    case "post_only":
    case "withdraw_only":
    case "requested":
      return "warn";
    default:
      return "neutral";
  }
}

export function formatWhen(value: string | null | undefined, locale: Locale): string {
  if (!value) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(locale === "en" ? "en-GB" : "vi-VN", {
    dateStyle: "short",
    timeStyle: "short",
    hour12: false,
  }).format(date);
}

export function roleKey(role: string): Key | null {
  const key = `role.${role}`;
  return isKey(key) ? key : null;
}

export function roleLabel(role: string, t: (key: Key) => string): string {
  const key = roleKey(role);
  return key ? t(key) : role;
}

export function shortId(value: string): string {
  return value.length > 8 ? value.slice(0, 8) : value;
}
