export type Staff = {
  token: string;
  staff_id: string;
  display_name: string;
  venue_id: string;
  roles: string[];
  expires_at: string;
  may_approve: boolean;
};

const KEY = "ops.session";

export function opsSessionMessage(address: string, nonce: string, issued: number): string {
  if (typeof window !== "undefined") {
    const venue = (window as Window & { __OPS_VENUE__?: string }).__OPS_VENUE__?.trim().toLowerCase();
    if (venue && venue !== "internal") {
      return `exchange.ops-session.v2\n${venue}\n${address}\n${nonce}\n${issued}`;
    }
  }
  return `ops-session\n${address}\n${nonce}\n${issued}`;
}

export function opsBase(): string {
  if (typeof window !== "undefined") {
    const view = window as Window & {
      __OPS_SAME_ORIGIN__?: boolean;
      __NEXT_PUBLIC_OPS_BASE_URL__?: string;
    };
    if (view.__OPS_SAME_ORIGIN__) return window.location.origin;
    if (view.__NEXT_PUBLIC_OPS_BASE_URL__) return view.__NEXT_PUBLIC_OPS_BASE_URL__.replace(/\/$/, "");
  }
  return process.env.NEXT_PUBLIC_OPS_BASE_URL || "http://127.0.0.1:8002";
}

export function loadStaff(): Staff | null {
  if (typeof window === "undefined") return null;
  const raw = sessionStorage.getItem(KEY);
  if (!raw) return null;
  try {
    const staff = JSON.parse(raw) as Staff;
    if (new Date(staff.expires_at).getTime() <= Date.now()) {
      sessionStorage.removeItem(KEY);
      return null;
    }
    return staff;
  } catch {
    return null;
  }
}

export function saveStaff(staff: Staff) {
  sessionStorage.setItem(KEY, JSON.stringify(staff));
}

export function clearStaff() {
  sessionStorage.removeItem(KEY);
}

export async function logoutStaff() {
  try {
    await opsFetch("/ops/session", { method: "DELETE" });
  } catch {
    /* still drop the local session */
  }
  clearStaff();
}

export function dualWaiting(status: number, code?: string) {
  return status === 409 || code === "APPROVAL_NEEDS_SECOND";
}

export type DualPending = {
  actor_a: string;
  reason: string;
  payload?: Record<string, unknown>;
  kind?: string;
  target?: string;
  peer_role?: string;
};

export function dualBody(
  pending: DualPending | null | undefined,
  local: Record<string, unknown>
): Record<string, unknown> {
  if (pending?.payload && typeof pending.payload === "object") return pending.payload;
  return local;
}

export function confirmingSeat(pending?: DualPending | null): boolean {
  const staff = loadStaff();
  return Boolean(pending?.actor_a && staff && staff.staff_id !== pending.actor_a);
}

export function dualMessage(
  ok: boolean,
  status: number,
  code: string | undefined,
  recorded: string,
  wait: string,
  self: string,
  fallback: string
) {
  if (ok) return recorded;
  if (dualWaiting(status, code)) return wait;
  if (code === "SELF_APPROVAL") return self;
  return fallback;
}

export async function opsJson<T>(
  path: string,
  init: RequestInit = {}
): Promise<{ ok: boolean; status: number; body: T }> {
  const response = await opsFetch(path, init);
  const body = (await response.json().catch(() => ({}))) as T;
  return { ok: response.ok, status: response.status, body };
}

export type StaffPeer = {
  id: string;
  display_name: string;
  roles: string[];
  disabled_at: string | null;
  is_system: boolean;
};

export async function loadPeers(role?: string): Promise<StaffPeer[]> {
  const { ok, body } = await opsJson<{ staff?: StaffPeer[] }>("/ops/staff");
  if (!ok) return [];
  const self = loadStaff()?.staff_id;
  return (body.staff ?? []).filter((row) => {
    if (row.disabled_at || row.is_system || row.id === self) return false;
    return !role || row.roles.includes(role);
  });
}

export function queryString(params: Record<string, string | number | boolean | undefined | null>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === null || value === "") continue;
    search.set(key, String(value));
  }
  const text = search.toString();
  return text ? `?${text}` : "";
}

export function apiMessage(code: string | undefined, fallback: string): string {
  return code || fallback;
}

export function toRfc3339(local: string): string {
  const date = new Date(local);
  return Number.isNaN(date.getTime()) ? local : date.toISOString();
}

export function localInputValue(date = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function marketHref(id: string): string {
  return `/markets/${id}`;
}

export function marketApiPath(id: string): string {
  return `/ops/markets/${id}`;
}

export function hasRole(staff: Staff | null, role: string): boolean {
  return Boolean(staff?.roles.includes(role));
}

export type ReasonCode = "reason.required" | "reason.tooLong" | "reason.digits";

export function reasonError(value: string): ReasonCode | null {
  const text = value.trim();
  if (!text) return "reason.required";
  if (text.length > 200) return "reason.tooLong";
  if (/\d{9}/.test(text)) return "reason.digits";
  return null;
}

export async function opsFetch(path: string, init: RequestInit = {}): Promise<Response> {
  const staff = loadStaff();
  const headers = new Headers(init.headers);
  if (staff) headers.set("Authorization", `Bearer ${staff.token}`);
  if (init.body && !headers.has("Content-Type")) headers.set("Content-Type", "application/json");
  const response = await fetch(`${opsBase()}${path}`, { ...init, headers });
  if (response.status === 401) {
    clearStaff();
    if (typeof window !== "undefined") window.location.assign("/?expired=1");
  }
  return response;
}
