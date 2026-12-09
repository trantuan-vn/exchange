import { toast } from "sonner";
import { getApiUrl, getExchangeClient } from "./api";
import { useExchangeStore } from "./store";

const STORAGE_KEY = "exchange.session";

type StoredSession = {
  token: string;
  accountId: string;
  signingAddress: string;
  expiresAt: string;
};

type PasskeySession = {
  token: string;
  account_id: string;
  expires_at: string;
  signing_address: string;
};

type RegisterOptions = {
  challenge: string;
  rp_id: string;
  rp_name: string;
  user_id: string;
  user_name: string;
  timeout_ms: number;
};

type LoginOptions = {
  challenge: string;
  rp_id: string;
  timeout_ms: number;
};

function bytesToBase64Url(bytes: ArrayBuffer): string {
  const view = new Uint8Array(bytes);
  let binary = "";
  for (const byte of view) binary += String.fromCharCode(byte);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

function base64UrlToBuffer(value: string): ArrayBuffer {
  const pad = value.length % 4 === 0 ? "" : "=".repeat(4 - (value.length % 4));
  const binary = atob(value.replaceAll("-", "+").replaceAll("_", "/") + pad);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return bytes.buffer;
}

function applySession(session: PasskeySession) {
  const stored: StoredSession = {
    token: session.token,
    accountId: session.account_id,
    signingAddress: session.signing_address,
    expiresAt: session.expires_at,
  };
  sessionStorage.setItem(STORAGE_KEY, JSON.stringify(stored));
  getExchangeClient().setSessionToken(session.token);
  useExchangeStore.getState().setSession(session.signing_address, session.account_id);
}

export function restoreSession() {
  if (typeof window === "undefined") return;
  const raw = sessionStorage.getItem(STORAGE_KEY);
  if (!raw) return;
  try {
    const stored = JSON.parse(raw) as StoredSession;
    if (!stored.token || !stored.accountId || Date.parse(stored.expiresAt) <= Date.now()) {
      sessionStorage.removeItem(STORAGE_KEY);
      return;
    }
    getExchangeClient().setSessionToken(stored.token);
    useExchangeStore.getState().setSession(stored.signingAddress, stored.accountId);
  } catch {
    sessionStorage.removeItem(STORAGE_KEY);
  }
}

export function forgetSession() {
  if (typeof window !== "undefined") sessionStorage.removeItem(STORAGE_KEY);
  const client = getExchangeClient();
  client.setSessionToken(null);
  useExchangeStore.getState().clearUser();
}

export async function endSession() {
  const client = getExchangeClient();
  try {
    if (client.rest.getSessionToken()) await client.rest.closeSession();
  } catch {
    // The server copy is already gone. Drop the local copy either way.
  }
  forgetSession();
}

async function postPasskey<T>(path: string, body: unknown): Promise<T> {
  const response = await fetch(`${getApiUrl()}${path}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    const payload = (await response.json().catch(() => null)) as { code?: string } | null;
    if (payload?.code === "BAD_SIGNATURE") throw new Error("Passkey không hợp lệ");
    throw new Error("Không mở được phiên");
  }
  return (await response.json()) as T;
}

function passkeyMessage(error: unknown): string {
  if (error instanceof DOMException && (error.name === "NotAllowedError" || error.name === "AbortError")) {
    return "Đã hủy passkey";
  }
  if (error instanceof Error && error.message) return error.message;
  return "Không mở được phiên";
}

function requirePasskey() {
  if (typeof window === "undefined" || !window.PublicKeyCredential) {
    throw new Error("Trình duyệt này không có passkey");
  }
}

export async function registerPasskey(): Promise<boolean> {
  try {
    requirePasskey();
    const options = await postPasskey<RegisterOptions>("/api/passkey/register/options", {});
    const credential = (await navigator.credentials.create({
      publicKey: {
        challenge: base64UrlToBuffer(options.challenge),
        rp: { id: options.rp_id, name: options.rp_name },
        user: {
          id: base64UrlToBuffer(options.user_id),
          name: options.user_name,
          displayName: options.rp_name,
        },
        pubKeyCredParams: [{ type: "public-key", alg: -7 }],
        timeout: options.timeout_ms,
        attestation: "none",
        authenticatorSelection: {
          residentKey: "required",
          userVerification: "required",
        },
      },
    })) as PublicKeyCredential | null;
    if (!credential) throw new Error("Đã hủy passkey");
    const attestation = credential.response as AuthenticatorAttestationResponse;
    const session = await postPasskey<PasskeySession>("/api/passkey/register", {
      credential_id: bytesToBase64Url(credential.rawId),
      client_data_json: bytesToBase64Url(attestation.clientDataJSON),
      attestation_object: bytesToBase64Url(attestation.attestationObject),
    });
    applySession(session);
    toast.success("Đã tạo passkey");
    return true;
  } catch (error) {
    toast.error(passkeyMessage(error));
    return false;
  }
}

export async function loginWithPasskey(): Promise<boolean> {
  try {
    requirePasskey();
    const options = await postPasskey<LoginOptions>("/api/passkey/login/options", {});
    const credential = (await navigator.credentials.get({
      publicKey: {
        challenge: base64UrlToBuffer(options.challenge),
        rpId: options.rp_id,
        timeout: options.timeout_ms,
        userVerification: "required",
      },
    })) as PublicKeyCredential | null;
    if (!credential) throw new Error("Đã hủy passkey");
    const assertion = credential.response as AuthenticatorAssertionResponse;
    const session = await postPasskey<PasskeySession>("/api/passkey/login", {
      credential_id: bytesToBase64Url(credential.rawId),
      authenticator_data: bytesToBase64Url(assertion.authenticatorData),
      client_data_json: bytesToBase64Url(assertion.clientDataJSON),
      signature: bytesToBase64Url(assertion.signature),
    });
    applySession(session);
    toast.success("Đã đăng nhập");
    return true;
  } catch (error) {
    toast.error(passkeyMessage(error));
    return false;
  }
}
