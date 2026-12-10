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

export function opsBase(): string {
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
