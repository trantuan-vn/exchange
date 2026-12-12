import { useUiStore } from "@/lib/ui-store";

/** Integer atom helpers. Display and preview must not multiply prices with floats. */

function dateLocale(): string {
  return useUiStore.getState().locale === "en" ? "en-GB" : "vi-VN";
}

export function decimalToAtoms(input: string, decimals: number): string | null {
  const trimmed = input.trim();
  if (!/^\d+(\.\d+)?$/.test(trimmed)) return null;
  const [whole, frac = ""] = trimmed.split(".");
  const scale = BigInt(10) ** BigInt(decimals);
  const wholeAtoms = BigInt(whole ?? "0") * scale;
  const fracDigits = frac.slice(0, decimals).padEnd(decimals, "0");
  const fracAtoms = fracDigits.length === 0 ? BigInt(0) : BigInt(fracDigits);
  const atoms = wholeAtoms + fracAtoms;
  if (atoms <= BigInt(0)) return null;
  return atoms.toString();
}

export function alignNearest(atoms: string, step: string): string {
  const value = BigInt(atoms);
  const tick = BigInt(step);
  if (tick <= BigInt(0)) return atoms;
  const quotient = value / tick;
  const remainder = value % tick;
  const rounded = remainder * BigInt(2) >= tick ? (quotient + BigInt(1)) * tick : quotient * tick;
  return rounded.toString();
}

export function formatAtoms(atoms: string, decimals: number): string {
  const negative = atoms.startsWith("-");
  const digits = (negative ? atoms.slice(1) : atoms).replace(/\D/g, "") || "0";
  const padded = digits.padStart(decimals + 1, "0");
  const whole = padded.slice(0, padded.length - decimals).replace(/^0+(?=\d)/, "") || "0";
  const fraction = decimals > 0 ? padded.slice(padded.length - decimals).replace(/0+$/, "") : "";
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const shown = fraction ? `${grouped}.${fraction}` : grouped;
  return negative ? `-${shown}` : shown;
}

/** Plain decimal string for an input field: no grouping, trailing zeros dropped. */
export function atomsToDecimal(atoms: string, decimals: number): string {
  return formatAtoms(atoms, decimals).replace(/,/g, "");
}

export function sumAtoms(...values: (string | null | undefined)[]): string {
  return values.reduce((total, value) => total + BigInt(value || "0"), BigInt(0)).toString();
}

export function fractionDigits(input: string): number {
  const [, frac = ""] = input.trim().split(".");
  return frac.length;
}

export function compareAtoms(left: string, right: string): number {
  const a = BigInt(left);
  const b = BigInt(right);
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

export function formatWhen(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return null;
  return new Intl.DateTimeFormat(dateLocale(), {
    timeZone: "Asia/Ho_Chi_Minh",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
  }).format(date);
}

export function formatWhenTime(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return null;
  return new Intl.DateTimeFormat(dateLocale(), {
    timeZone: "Asia/Ho_Chi_Minh",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function maskId(value: string): string {
  const compact = value.replace(/\s/g, "");
  if (compact.length <= 3) return "•••";
  return `${"•".repeat(Math.max(4, compact.length - 3))}${compact.slice(-3)}`;
}

export function shortenName(name: string): string {
  const trimmed = name.trim();
  if (trimmed.length <= 18) return trimmed;
  return `${trimmed.slice(0, 17)}…`;
}

export function shortenAddress(address: string): string {
  if (address.length <= 12) return address;
  return `${address.slice(0, 6)}…${address.slice(-4)}`;
}
