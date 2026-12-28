"use client";

import { useCallback, useEffect, useState } from "react";
import { getApiUrl } from "@/lib/api";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { formatWhenTime } from "@/lib/money";
import { translate, useT, type I18nKey } from "@/lib/i18n";
import { useUiStore } from "@/lib/ui-store";

type ApiKeyView = {
  id: string;
  key_id: string;
  label: string;
  can_read: boolean;
  can_trade: boolean;
  ip_allowlist: string[];
  created_at: string;
  revoked_at?: string | null;
  last_used_at?: string | null;
};

type CreatedKey = {
  id: string;
  key_id: string;
  secret: string;
  label: string;
  can_read: boolean;
  can_trade: boolean;
  ip_allowlist: string[];
  created_at: string;
};

async function apiJson<T>(path: string, token: string | null, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body) headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);
  const response = await fetch(`${getApiUrl()}${path}`, { ...init, headers });
  const payload = (await response.json().catch(() => null)) as { error?: string } | T | null;
  if (!response.ok) {
    const message = payload && typeof payload === "object" && "error" in payload ? payload.error : undefined;
    throw new Error(message || "Request failed");
  }
  return payload as T;
}

function scopes(key: { can_read: boolean; can_trade: boolean }, t: (key: I18nKey) => string): string {
  return [key.can_read ? t("account.api.read") : null, key.can_trade ? t("account.api.trade") : null]
    .filter(Boolean)
    .join(", ");
}

export function ApiKeysPanel() {
  const t = useT();
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const [keys, setKeys] = useState<ApiKeyView[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [label, setLabel] = useState("");
  const [canRead, setCanRead] = useState(true);
  const [canTrade, setCanTrade] = useState(false);
  const [allowlist, setAllowlist] = useState("");
  const [busy, setBusy] = useState(false);
  const [created, setCreated] = useState<CreatedKey | null>(null);
  const [copied, setCopied] = useState<"key" | "secret" | null>(null);

  const load = useCallback(async () => {
    const token = client.rest.getSessionToken();
    const next = await apiJson<{ keys: ApiKeyView[] }>("/api/keys", token);
    setKeys(next.keys);
  }, [client]);

  useEffect(() => {
    if (!isAuthenticated) return;
    let cancelled = false;
    void load().catch(() => {
      if (!cancelled) setError(translate(useUiStore.getState().locale, "account.api.failed"));
    });
    return () => {
      cancelled = true;
    };
  }, [isAuthenticated, load]);

  if (!isAuthenticated) {
    return (
      <p className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">{t("account.api.login")}</p>
    );
  }

  const copy = (kind: "key" | "secret", value: string) => {
    void navigator.clipboard.writeText(value).then(() => {
      setCopied(kind);
      window.setTimeout(() => setCopied((current) => (current === kind ? null : current)), 1500);
    });
  };

  const create = async () => {
    const name = label.trim();
    const ips = allowlist
      .split(/[\s,]+/)
      .map((item) => item.trim())
      .filter(Boolean);
    if (name.length < 1 || name.length > 64 || (!canRead && !canTrade)) {
      setError(t("account.api.failed"));
      return;
    }
    if (canTrade && ips.length === 0) {
      setError(t("account.api.allowlistHint"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const token = client.rest.getSessionToken();
      const next = await apiJson<CreatedKey>("/api/keys", token, {
        method: "POST",
        body: JSON.stringify({ label: name, can_read: canRead, can_trade: canTrade, ip_allowlist: ips }),
      });
      setCreated(next);
      setCopied(null);
      setLabel("");
      setAllowlist("");
      await load();
    } catch (err) {
      setError(err instanceof Error && err.message ? err.message : t("account.api.failed"));
    } finally {
      setBusy(false);
    }
  };

  const revoke = async (id: string) => {
    setError(null);
    try {
      const token = client.rest.getSessionToken();
      const result = await apiJson<{ id: string; revoked_at: string }>(
        `/api/keys/${encodeURIComponent(id)}/revoke`,
        token,
        {
          method: "POST",
          body: "{}",
        }
      );
      setKeys(
        (current) => current?.map((key) => (key.id === id ? { ...key, revoked_at: result.revoked_at } : key)) ?? current
      );
    } catch (err) {
      setError(err instanceof Error && err.message ? err.message : t("account.api.failed"));
    }
  };

  return (
    <div className="grid items-start gap-4 lg:grid-cols-2">
      <p className="text-sm text-text-dim lg:col-span-2">{t("account.api.lead")}</p>
      {created && (
        <section className="rounded-lg border border-brand/40 bg-surface p-4 lg:col-span-2">
          <p className="text-sm text-text">{t("account.api.secretOnce")}</p>
          <CopyRow
            label={t("account.api.keyId")}
            value={created.key_id}
            action={copied === "key" ? t("account.api.copied") : t("account.api.copy")}
            onCopy={() => copy("key", created.key_id)}
          />
          <CopyRow
            label="Secret"
            value={created.secret}
            action={copied === "secret" ? t("account.api.copied") : t("account.api.copy")}
            onCopy={() => copy("secret", created.secret)}
          />
        </section>
      )}
      <form
        className="space-y-3 rounded-lg border border-line bg-surface p-4"
        onSubmit={(event) => {
          event.preventDefault();
          void create();
        }}
      >
        <label className="block text-xs text-text-dim">
          {t("account.api.label")}
          <input
            className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
            value={label}
            maxLength={64}
            onChange={(event) => setLabel(event.target.value)}
          />
        </label>
        <div className="flex gap-4 text-sm text-text">
          <label className="inline-flex items-center gap-2">
            <input type="checkbox" checked={canRead} onChange={(event) => setCanRead(event.target.checked)} />
            {t("account.api.read")}
          </label>
          <label className="inline-flex items-center gap-2">
            <input type="checkbox" checked={canTrade} onChange={(event) => setCanTrade(event.target.checked)} />
            {t("account.api.trade")}
          </label>
        </div>
        <label className="block text-xs text-text-dim">
          {t("account.api.allowlist")}
          <textarea
            className="mt-1 min-h-20 w-full rounded-md border border-line bg-surface-2 px-2 py-2 font-mono text-sm text-text"
            value={allowlist}
            placeholder="203.0.113.10/32"
            onChange={(event) => setAllowlist(event.target.value)}
          />
        </label>
        <p className="text-xs text-text-dim">{t("account.api.allowlistHint")}</p>
        <p className="text-xs text-text-dim">
          Withdraw stays off until a later signed step. This form does not turn it on.
        </p>
        {error && <p className="text-sm text-down">{error}</p>}
        <button
          type="submit"
          disabled={busy}
          className="inline-flex h-9 items-center rounded-md bg-brand px-3 text-sm font-medium text-primary-foreground disabled:opacity-60"
        >
          {busy ? t("account.api.creating") : t("account.api.create")}
        </button>
      </form>
      <section className="rounded-lg border border-line bg-surface p-4">
        {keys === null ? (
          error ? null : (
            <p className="text-sm text-text-dim">{t("account.api.loading")}</p>
          )
        ) : keys.length === 0 ? (
          <p className="text-sm text-text">{t("account.api.empty")}</p>
        ) : (
          <ul className="divide-y divide-line">
            {keys.map((key) => {
              const revoked = Boolean(key.revoked_at);
              return (
                <li key={key.id} className="flex flex-wrap items-start justify-between gap-3 py-3 first:pt-0 last:pb-0">
                  <div className="min-w-0">
                    <p className="text-sm text-text">
                      {key.label} <span className="font-mono text-xs text-text-dim">{key.key_id}</span>
                    </p>
                    <p className="mt-1 text-xs text-text-dim">
                      {scopes(key, t)}
                      {key.ip_allowlist.length > 0 ? ` · ${key.ip_allowlist.join(", ")}` : ""}
                    </p>
                    <p className="mt-1 text-xs text-text-dim">
                      {t("account.api.lastUsed")}: {formatWhenTime(key.last_used_at) ?? t("account.api.never")}
                      {revoked ? ` · ${t("account.api.revoked")} ${formatWhenTime(key.revoked_at) ?? ""}` : ""}
                    </p>
                  </div>
                  {revoked ? null : (
                    <button type="button" className="text-sm text-down" onClick={() => void revoke(key.id)}>
                      {t("account.api.revoke")}
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </section>
    </div>
  );
}

function CopyRow({
  label,
  value,
  action,
  onCopy,
}: {
  label: string;
  value: string;
  action: string;
  onCopy: () => void;
}) {
  return (
    <div className="mt-3">
      <p className="text-xs text-text-dim">{label}</p>
      <div className="mt-1 flex items-start gap-2">
        <code className="min-w-0 flex-1 break-all rounded-md border border-line bg-surface-2 px-2 py-1.5 font-mono text-xs text-text">
          {value}
        </code>
        <button type="button" className="shrink-0 text-sm text-brand" onClick={onCopy}>
          {action}
        </button>
      </div>
    </div>
  );
}
