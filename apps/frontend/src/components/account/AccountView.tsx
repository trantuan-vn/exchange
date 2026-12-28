"use client";

import { useEffect, useState } from "react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { endSession } from "@/lib/session";
import { formatWhenTime, maskId, shortenAddress, shortenName } from "@/lib/money";
import { KycForm } from "@/components/account/KycForm";
import { accountSentence, documentLabel, isForeignParty, partyKindLabel, type PartyKind } from "@/lib/labels";
import { DOC_KINDS, FIELD_LABELS, compactPassport, digitsOnly, normalizeAlpha2, type Owner } from "@/lib/kyc-form";
import { transferError } from "@/lib/transfers";
import { ApiError, type BankAccount } from "@exchange/sdk";
import { toast } from "sonner";
import { useT } from "@/lib/i18n";
import { getApiUrl } from "@/lib/api";

type Doc = {
  document_id: string;
  kind: string;
  plaintext_sha256: string;
  created_at: string;
};

type Application = {
  status: string;
  party_kind: string | null;
  submitted_at: string | null;
  decision: string | null;
  decision_reason: string | null;
  fields: Record<string, string>;
  beneficial_owners: Owner[];
  documents: Doc[];
  uploaded_documents: Doc[];
};

const SENSITIVE = new Set(["national_id", "passport_number", "representative_id"]);

export function AccountView() {
  const t = useT();
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const userAddress = useExchangeStore((state) => state.userAddress);
  const kycGate = useExchangeStore((state) => state.kycGate);
  const setAccountProfile = useExchangeStore((state) => state.setAccountProfile);
  const [app, setApp] = useState<Application | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [kycOff, setKycOff] = useState(false);
  const [unreadable, setUnreadable] = useState(false);
  const [kind, setKind] = useState<PartyKind>("vn_individual");
  const [fields, setFields] = useState<Record<string, string>>({ nationality: "VN" });
  const [docs, setDocs] = useState<Record<string, string>>({});
  const [previews, setPreviews] = useState<Record<string, { url: string; type: string; name: string }>>({});
  const [owners, setOwners] = useState<Owner[]>([
    { full_name: "", id_kind: "national_id", id_number: "", nationality: "VN" },
  ]);
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState(false);
  const [exportVenue, setExportVenue] = useState("");
  const [exportNote, setExportNote] = useState<string | null>(null);
  const [destinations, setDestinations] = useState<string[] | null>(null);
  const [destinationError, setDestinationError] = useState<string | null>(null);

  const load = async () => {
    const next = await client.rest.getKycApplication();
    setUnreadable(false);
    const name = next.fields.full_name || next.fields.legal_name || null;
    const closeOnly =
      typeof next.close_only === "boolean"
        ? next.close_only
        : typeof next.close_position === "boolean"
          ? next.close_position
          : null;
    setAccountProfile({
      status: next.status,
      partyKind: next.party_kind,
      displayName: name ? shortenName(name) : null,
      kycGate: "ready",
      closeOnly,
    });
    setApp({
      status: next.status,
      party_kind: next.party_kind,
      submitted_at: next.submitted_at,
      decision: next.decision,
      decision_reason: next.decision_reason,
      fields: next.fields,
      beneficial_owners: next.beneficial_owners.map((owner) => ({
        full_name: owner.full_name,
        id_kind: owner.id_kind,
        id_number: owner.id_number,
        nationality: owner.nationality ?? "",
      })),
      documents: next.documents,
      uploaded_documents: next.uploaded_documents ?? [],
    });
    const uploaded: Record<string, string> = {};
    for (const doc of next.uploaded_documents ?? []) {
      uploaded[doc.kind] = doc.document_id;
    }
    setDocs((prev) => ({ ...uploaded, ...prev }));
    if (next.status === "draft") {
      if (
        next.party_kind === "vn_individual" ||
        next.party_kind === "foreign_individual" ||
        next.party_kind === "vn_organization" ||
        next.party_kind === "foreign_organization"
      ) {
        setKind(next.party_kind);
      }
      if (Object.keys(next.fields).length > 0) {
        setFields((prev) => ({ ...prev, ...next.fields }));
      }
      if (next.beneficial_owners.length > 0) {
        setOwners(
          next.beneficial_owners.map((owner) => ({
            full_name: owner.full_name,
            id_kind: owner.id_kind,
            id_number: owner.id_number,
            nationality: owner.nationality ?? "",
          }))
        );
      }
      if (next.decision === "approved") {
        setEditing(true);
      }
    } else if (next.status !== "approved") {
      setEditing(false);
    }
  };

  useEffect(() => {
    return () => {
      for (const preview of Object.values(previews)) URL.revokeObjectURL(preview.url);
    };
    // Revoke preview URLs when the account view unmounts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!isAuthenticated) return;
    if (kycGate === "disabled") {
      setKycOff(true);
      setError(null);
      return;
    }
    if (kycGate === "loading") return;
    let cancelled = false;
    void load().catch((err: unknown) => {
      if (cancelled) return;
      const disabled = err instanceof ApiError && err.code === "KYC_DISABLED";
      if (disabled) {
        setKycOff(true);
        setError(null);
        return;
      }
      if (err instanceof ApiError && err.code === "KYC_UNREADABLE") {
        setUnreadable(true);
        setError("Hồ sơ đã lưu không giải mã được. Nhập lại rồi nộp để ghi bản mới.");
        return;
      }
      setError("Không đọc được hồ sơ.");
    });
    return () => {
      cancelled = true;
    };
    // load closes over the client; re-run when the session changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [client, isAuthenticated, kycGate]);

  useEffect(() => {
    if (!isAuthenticated || kycOff || kycGate === "disabled" || kycGate === "loading") return;
    const token = client.rest.getSessionToken();
    if (!token) return;
    let cancelled = false;
    fetch(`${getApiUrl()}/api/kyc/export-destinations`, {
      headers: { Authorization: `Bearer ${token}` },
    })
      .then(async (response) => {
        if (!response.ok) throw new Error("destinations");
        return (await response.json()) as { destinations?: string[] };
      })
      .then((body) => {
        if (cancelled) return;
        const next = (body.destinations ?? []).filter((id) => id.trim().length >= 2);
        setDestinations(next);
        setDestinationError(null);
        setExportVenue((current) => (current && next.includes(current) ? current : (next[0] ?? "")));
      })
      .catch(() => {
        if (!cancelled) {
          setDestinations([]);
          setDestinationError("Không đọc được danh sách sổ đích.");
        }
      });
    return () => {
      cancelled = true;
    };
  }, [client, isAuthenticated, kycGate, kycOff]);

  const signOut = () => {
    void endSession().finally(() => toast.success("Đã thoát"));
  };

  if (!isAuthenticated) {
    return <p className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">{t("account.login")}</p>;
  }

  if (kycOff || kycGate === "disabled") {
    return (
      <div className="grid gap-4">
        <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
          <h2 className="text-sm text-text-dim">{t("account.internalTitle")}</h2>
          <p className="mt-2 text-sm text-text">{t("account.internalLead")}</p>
          {userAddress && (
            <p className="mt-3 text-sm text-text">
              <span className="text-text-dim">{t("account.signing")}. </span>
              <span className="num">
                {userAddress.startsWith("passkey:") ? t("auth.account") : shortenAddress(userAddress)}
              </span>
            </p>
          )}
          <p className="mt-2 text-sm text-text">{t("account.internalReady")}</p>
          <button type="button" className="mt-3 text-sm text-brand" onClick={signOut}>
            {t("auth.logout")}
          </button>
        </section>
      </div>
    );
  }

  if (!app && unreadable) {
    return (
      <div className="grid gap-4">
        <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
          <h2 className="text-sm text-text-dim">Hồ sơ</h2>
          <p className="mt-3 text-sm text-danger">{error}</p>
          <p className="mt-2 text-sm text-text">
            Bản đã duyệt vẫn còn trên sổ, nhưng khóa giải mã hiện tại không mở được. Tải lại giấy tờ rồi nộp hồ sơ mới.
          </p>
          <KycForm
            kind={kind}
            fields={fields}
            docs={docs}
            previews={previews}
            owners={owners}
            busy={busy}
            formError={error}
            onKindChange={(next) => {
              setKind(next);
              setFields((prev) => ({
                ...prev,
                nationality:
                  next === "vn_individual" ? "VN" : prev.nationality === "VN" ? "" : (prev.nationality ?? ""),
              }));
            }}
            onFieldsChange={setFields}
            onOwnersChange={setOwners}
            onUpload={(docKind, file) => void upload(docKind, file)}
            onSubmit={(prepared, nextOwners) => void submit(prepared, nextOwners)}
          />
        </section>
      </div>
    );
  }

  if (!app) {
    return <p className="text-sm text-text-dim">{error ?? t("account.reading")}</p>;
  }

  const editingApproved = app.decision === "approved" && (app.status === "approved" || app.status === "draft");
  const readOnly = app.status !== "draft" && !editing;
  const when = formatWhenTime(app.submitted_at);

  return (
    <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1.15fr)_minmax(20rem,0.85fr)]">
      <section className="rounded-lg border border-line bg-surface p-4 md:p-5 xl:col-span-2">
        <h2 className="text-sm text-text-dim">Chuyển hồ sơ</h2>
        <p className="mt-2 text-sm text-text">Gói xuất không chứa số dư, phiên, hay khóa API.</p>
        {destinationError ? <p className="mt-3 text-sm text-danger">{destinationError}</p> : null}
        {destinationError ? null : destinations === null ? (
          <p className="mt-3 text-sm text-text-dim">Đang đọc danh sách sổ.</p>
        ) : destinations.length === 0 ? (
          <p className="mt-3 text-sm text-text">Hiện chưa có sổ khác đang mở để nhận hồ sơ.</p>
        ) : (
          <form
            className="mt-3 flex flex-wrap items-end gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              const token = client.rest.getSessionToken();
              if (!token || !destinations?.includes(exportVenue)) return;
              const statement = "identity-only";
              const bytes = new TextEncoder().encode(statement);
              crypto.subtle.digest("SHA-256", bytes).then(async (digest) => {
                const hash = [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
                const response = await fetch(`${getApiUrl()}/api/kyc/export-consent`, {
                  method: "POST",
                  headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
                  body: JSON.stringify({ destination_venue: exportVenue, statement_sha256: hash }),
                });
                setExportNote(response.ok ? "Đã ghi đồng ý. Gói không có số dư." : "Chưa ghi được đồng ý.");
              });
            }}
          >
            <label className="text-xs text-text-dim">
              Sổ đích
              <select
                className="mt-1 h-9 min-w-48 rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
                value={exportVenue}
                onChange={(event) => setExportVenue(event.target.value)}
              >
                {(destinations ?? []).map((id) => (
                  <option key={id} value={id}>
                    {venueLabel(id)}
                  </option>
                ))}
              </select>
            </label>
            <button
              type="submit"
              disabled={!destinations?.includes(exportVenue)}
              className="h-9 rounded-md bg-surface-2 px-3 text-sm text-text disabled:opacity-50"
            >
              Đồng ý xuất
            </button>
          </form>
        )}
        {exportNote ? <p className="mt-2 text-sm text-text-dim">{exportNote}</p> : null}
      </section>
      <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
        <h2 className="text-sm text-text-dim">Hồ sơ</h2>
        {app.decision === "rejected" ? (
          <div className="mt-3 rounded-md border border-line bg-canvas px-3 py-2 text-sm">
            <p className="text-danger">Hồ sơ bị từ chối. Sửa lại rồi nộp lại.</p>
            {app.decision_reason ? <p className="mt-1 text-text">Lý do: {app.decision_reason}</p> : null}
            {Object.keys(app.fields).length === 0 ? (
              <p className="mt-1 text-text-dim">Không đọc lại được thông tin đã nộp. Nhập lại hồ sơ rồi gửi.</p>
            ) : null}
          </div>
        ) : null}
        {error && readOnly ? <p className="mt-3 text-sm text-danger">{error}</p> : null}
        {readOnly ? (
          <>
            <ReadOnlyProfile app={app} />
            {app.status === "approved" && (
              <div className="mt-4 border-t border-line pt-4">
                <p className="text-sm text-text-dim">
                  Hồ sơ đã được duyệt. Bấm sửa để mở các ô nhập. Hồ sơ vẫn giữ trạng thái đã duyệt cho đến khi bạn nộp
                  lại.
                </p>
                <button
                  type="button"
                  disabled={busy}
                  className="mt-3 h-9 rounded-md bg-brand px-3 text-sm font-medium text-[#0e1110] disabled:opacity-50"
                  onClick={() => startEdit()}
                >
                  Chỉnh sửa hồ sơ
                </button>
              </div>
            )}
            {app.status === "in_review" ? (
              <p className="mt-4 text-sm text-text-dim">Hồ sơ đang được xét duyệt, chưa sửa được.</p>
            ) : null}
          </>
        ) : (
          <KycForm
            kind={kind}
            fields={fields}
            docs={docs}
            previews={previews}
            owners={owners}
            busy={busy}
            formError={error}
            onKindChange={(next) => {
              setKind(next);
              setError(null);
              setFields((prev) => ({
                ...prev,
                nationality:
                  next === "vn_individual" ? "VN" : prev.nationality === "VN" ? "" : (prev.nationality ?? ""),
              }));
            }}
            onFieldsChange={setFields}
            onOwnersChange={setOwners}
            onUpload={(docKind, file) => void upload(docKind, file)}
            onSubmit={(prepared, nextOwners) => void submit(prepared, nextOwners)}
            onCancel={editingApproved ? () => void cancelEdit() : undefined}
            editingApproved={editingApproved}
          />
        )}
      </section>

      <div className="grid gap-4">
        <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
          <h2 className="text-sm text-text-dim">Trạng thái</h2>
          <p className="mt-2 text-sm text-text">
            {editing && app.status === "approved"
              ? "Hồ sơ đã được duyệt."
              : app.status === "draft" && app.decision === "approved"
                ? "Đang sửa hồ sơ đã duyệt."
                : accountSentence(app.status)}{" "}
            <span className="text-text-dim">{app.status}</span>
          </p>
          {when && <p className="mt-1 text-sm text-text-dim">Nộp lúc {when}</p>}
          {app.decision === "rejected" ? <p className="mt-1 text-sm text-danger">Lần nộp trước bị từ chối.</p> : null}
          <button type="button" className="mt-3 text-sm text-brand" onClick={signOut}>
            Thoát
          </button>
        </section>
        <BankCard app={app} />
        <DevicesCard />
      </div>
    </div>
  );

  function fillDraft(source: Application) {
    if (
      source.party_kind === "vn_individual" ||
      source.party_kind === "foreign_individual" ||
      source.party_kind === "vn_organization" ||
      source.party_kind === "foreign_organization"
    ) {
      setKind(source.party_kind);
    }
    if (Object.keys(source.fields).length > 0) {
      setFields((prev) => ({ ...prev, ...source.fields }));
    }
    if (source.beneficial_owners.length > 0) {
      setOwners(
        source.beneficial_owners.map((owner) => ({
          full_name: owner.full_name,
          id_kind: owner.id_kind,
          id_number: owner.id_number,
          nationality: owner.nationality ?? "",
        }))
      );
    }
  }

  function startEdit() {
    if (!app) return;
    setError(null);
    fillDraft(app);
    setEditing(true);
    toast.success("Có thể sửa hồ sơ");
  }

  async function ensureDraftForChange() {
    if (app?.status === "draft") return;
    if (app && app.status !== "approved") {
      throw new Error("not editable");
    }
    try {
      await client.rest.reopenKycApplication();
    } catch (err) {
      if (!unreadable) throw err;
    }
    if (app) setApp({ ...app, status: "draft" });
  }

  async function cancelEdit() {
    if (!app) return;
    setError(null);
    setBusy(true);
    try {
      if (app.status === "draft" && app.decision === "approved") {
        await client.rest.cancelKycEdit();
      }
      setEditing(false);
      await load();
      toast.success("Giữ hồ sơ đã duyệt");
    } catch {
      setError("Chưa giữ lại được hồ sơ đã duyệt.");
    } finally {
      setBusy(false);
    }
  }

  async function upload(docKind: string, file: File | null) {
    if (!file) return;
    setError(null);
    setBusy(true);
    try {
      await ensureDraftForChange();
      const uploaded = await client.rest.uploadKycDocument(docKind, file);
      setDocs((prev) => ({ ...prev, [docKind]: uploaded.document_id }));
      setPreviews((prev) => {
        if (prev[docKind]) URL.revokeObjectURL(prev[docKind].url);
        const type = file.type || (file.name.toLowerCase().endsWith(".pdf") ? "application/pdf" : "image/jpeg");
        return { ...prev, [docKind]: { url: URL.createObjectURL(file), type, name: file.name } };
      });
    } catch {
      setError("Tệp không được nhận. Chỉ JPEG, PNG hoặc PDF.");
    } finally {
      setBusy(false);
    }
  }

  async function submit(prepared: Record<string, string>, nextOwners: Owner[]) {
    setError(null);
    setBusy(true);
    try {
      await ensureDraftForChange();
      const document_ids = DOC_KINDS[kind].map((item) => docs[item]).filter(Boolean);
      const organization = kind === "vn_organization" || kind === "foreign_organization";
      await client.rest.submitKycApplication({
        party_kind: kind,
        ...prepared,
        document_ids,
        beneficial_owners: organization
          ? nextOwners.map((owner) => ({
              ...owner,
              id_kind: kind === "foreign_organization" ? "passport" : owner.id_kind,
              id_number:
                kind === "foreign_organization" || owner.id_kind === "passport"
                  ? compactPassport(owner.id_number)
                  : digitsOnly(owner.id_number),
              nationality:
                kind === "foreign_organization" || owner.id_kind === "passport"
                  ? normalizeAlpha2(owner.nationality)
                  : "VN",
            }))
          : [],
      });
      await load();
      toast.success("Đã nộp hồ sơ");
    } catch (err: unknown) {
      setError(kycSubmitError(err));
    } finally {
      setBusy(false);
    }
  }
}

function venueLabel(id: string): string {
  if (id === "vn") return "Sổ Việt Nam (vn)";
  if (id === "intl") return "Sổ quốc tế (intl)";
  if (id === "internal") return "Sổ thử (internal)";
  return id;
}

function deviceLabel(userAgent: string): string {
  const ua = userAgent.trim();
  if (!ua) return "Trình duyệt không gửi tên";
  const browser = /Edg\//.test(ua)
    ? "Edge"
    : /Chrome\//.test(ua)
      ? "Chrome"
      : /Firefox\//.test(ua)
        ? "Firefox"
        : /Safari\//.test(ua)
          ? "Safari"
          : "Trình duyệt";
  const system = /iPhone|iPad/.test(ua)
    ? "iOS"
    : /Android/.test(ua)
      ? "Android"
      : /Mac OS X/.test(ua)
        ? "macOS"
        : /Windows/.test(ua)
          ? "Windows"
          : /Linux/.test(ua)
            ? "Linux"
            : null;
  return system ? `${browser} trên ${system}` : browser;
}

type DeviceRow = {
  id: string;
  user_agent: string;
  last_ip: string | null;
  last_seen_at: string;
  current: boolean;
};

function DevicesCard() {
  const client = useExchangeClient();
  const token = client.rest.getSessionToken();
  const [devices, setDevices] = useState<DeviceRow[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!token) return;
    let cancelled = false;
    fetch(`${getApiUrl()}/api/devices`, { headers: { Authorization: `Bearer ${token}` } })
      .then(async (response) => {
        if (!response.ok) throw new Error("devices");
        return (await response.json()) as { devices?: DeviceRow[] };
      })
      .then((body) => {
        if (!cancelled) {
          setDevices(body.devices ?? []);
          setProblem(null);
        }
      })
      .catch(() => {
        if (!cancelled) setProblem("Không đọc được danh sách thiết bị.");
      });
    return () => {
      cancelled = true;
    };
  }, [token]);

  return (
    <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
      <h2 className="text-sm text-text-dim">Thiết bị</h2>
      {!token ? (
        <p className="mt-2 text-sm text-text">Phiên đã hết. Đăng nhập lại.</p>
      ) : problem ? (
        <p className="mt-2 text-sm text-text">{problem}</p>
      ) : devices === null ? (
        <p className="mt-2 text-sm text-text-dim">Đang đọc thiết bị.</p>
      ) : devices.length === 0 ? (
        <p className="mt-2 text-sm text-text">Chưa có thiết bị nào được ghi.</p>
      ) : (
        <ul className="mt-3 space-y-3">
          {devices.map((device) => (
            <li key={device.id} className="text-sm text-text">
              <p>
                {deviceLabel(device.user_agent)}
                {device.current ? <span className="text-text-dim"> · trình duyệt này</span> : null}
              </p>
              <p className="mt-1 text-text-dim">
                {device.last_ip ? <span className="num">{device.last_ip}</span> : "Chưa ghi IP"}
                {formatWhenTime(device.last_seen_at) ? ` · ${formatWhenTime(device.last_seen_at)}` : ""}
              </p>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function BankCard({ app }: { app: Application }) {
  const client = useExchangeClient();
  const foreign = isForeignParty(app.party_kind);
  const approved = app.status === "approved";
  const [accounts, setAccounts] = useState<BankAccount[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [number, setNumber] = useState("");
  const [holder, setHolder] = useState(app.fields.full_name || app.fields.legal_name || "");
  const [bankCode, setBankCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [formError, setFormError] = useState<{ sentence: string; code?: string } | null>(null);

  useEffect(() => {
    let cancelled = false;
    client.rest
      .getBankAccounts()
      .then((next) => {
        if (!cancelled) setAccounts(next);
      })
      .catch((error: unknown) => {
        if (!cancelled) setProblem(transferError(error, "Không đọc được tài khoản ngân hàng.").sentence);
      });
    return () => {
      cancelled = true;
    };
  }, [client]);

  const dedicated = accounts?.find((row) => row.kind === "dedicated") ?? null;
  const linked = accounts?.filter((row) => row.kind === "linked") ?? [];
  const profileRef = (app.fields.dedicated_account_ref ?? "").replace(/\D/g, "");
  const digits = number.replace(/\D/g, "");
  const canLink = !busy && digits.length >= 6 && digits.length <= 20 && holder.trim() !== "" && bankCode.trim() !== "";

  async function link() {
    if (!canLink) return;
    setBusy(true);
    setFormError(null);
    try {
      const row = await client.rest.linkBankAccount({
        account_number: digits,
        holder_name: holder.trim(),
        bank_code: bankCode.trim(),
      });
      setAccounts((prev) => {
        const next = prev ?? [];
        return next.some((item) => item.id === row.id)
          ? next.map((item) => (item.id === row.id ? row : item))
          : [...next, row];
      });
      setNumber("");
      setProblem(null);
      toast.success(row.last4 ? `Đã liên kết tài khoản ••••${row.last4}` : "Đã liên kết tài khoản");
    } catch (error) {
      setFormError(transferError(error, "Không liên kết được tài khoản."));
    } finally {
      setBusy(false);
    }
  }

  const linkForm = (
    <form
      className="grid gap-3 sm:grid-cols-2"
      onSubmit={(event) => {
        event.preventDefault();
        void link();
      }}
    >
      <p className="text-xs text-text-dim sm:col-span-2">
        Chỉ liên kết tài khoản đứng tên bạn. Tên chủ tài khoản phải khớp hồ sơ đã duyệt.
      </p>
      <label className="block text-xs text-text-dim">
        Số tài khoản
        <input
          className="num mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-left text-sm text-text"
          inputMode="numeric"
          autoComplete="off"
          value={number}
          onChange={(event) => setNumber(event.target.value)}
        />
      </label>
      <label className="block text-xs text-text-dim">
        Tên chủ tài khoản
        <input
          className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
          value={holder}
          onChange={(event) => setHolder(event.target.value)}
        />
      </label>
      <label className="block text-xs text-text-dim">
        Mã ngân hàng
        <input
          className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
          maxLength={32}
          value={bankCode}
          onChange={(event) => setBankCode(event.target.value)}
        />
      </label>
      {formError && (
        <p className="text-sm text-danger sm:col-span-2">
          {formError.sentence} {formError.code && <span className="text-text-dim">{formError.code}</span>}
        </p>
      )}
      <button
        type="submit"
        disabled={!canLink}
        className="h-9 justify-self-start rounded-md bg-surface-2 px-3 text-sm text-text disabled:opacity-50 sm:col-span-2"
      >
        {busy ? "Đang liên kết" : "Liên kết tài khoản"}
      </button>
    </form>
  );

  return (
    <section className="rounded-lg border border-line bg-surface p-4">
      <h2 className="text-sm text-text-dim">Ngân hàng</h2>
      {problem ? (
        <div className="mt-2 space-y-3">
          <p className="text-sm text-text">{problem}</p>
          {approved && !foreign ? linkForm : null}
        </div>
      ) : accounts === null ? (
        <p className="mt-2 text-sm text-text-dim">Đang đọc tài khoản ngân hàng.</p>
      ) : foreign || dedicated ? (
        <div className="mt-2 space-y-2 text-sm">
          {dedicated ? (
            <p className="text-text">
              Tài khoản chuyên dùng{" "}
              {dedicated.last4 ? (
                <span className="num">••••{dedicated.last4}</span>
              ) : (
                <span>chưa đọc được số</span>
              )}
              <span className="text-text-dim"> · {dedicated.bank_code}</span>
            </p>
          ) : profileRef.length >= 4 ? (
            <p className="text-text">
              Tài khoản chuyên dùng theo hồ sơ <span className="num">••••{profileRef.slice(-4)}</span>
            </p>
          ) : (
            <p className="text-text">Chưa có tài khoản chuyên dùng trên hồ sơ đã duyệt.</p>
          )}
          <p className="text-text-dim">
            Nhà đầu tư nước ngoài có đúng một tài khoản chuyên dùng. Đổi tài khoản là nộp hồ sơ mới, không thêm tài
            khoản thứ hai.
          </p>
        </div>
      ) : (
        <div className="mt-2 space-y-3">
          {linked.length === 0 ? (
            <p className="text-sm text-text">Chưa liên kết tài khoản nào.</p>
          ) : (
            <ul className="space-y-1 text-sm">
              {linked.map((row) => (
                <li key={row.id} className="text-text">
                  {row.last4 ? (
                    <span className="num">••••{row.last4}</span>
                  ) : (
                    <span>Đã liên kết, chưa đọc được số</span>
                  )}
                  <span className="text-text-dim"> · {row.bank_code}</span>
                </li>
              ))}
            </ul>
          )}
          {linked.some((row) => row.last4 === "") ? (
            <p className="text-sm text-text-dim">
              Bản đã lưu không giải mã được. Khai báo lại đúng số tài khoản để ghi bản mới.
            </p>
          ) : null}
          {!approved ? (
            <p className="text-sm text-text-dim">Liên kết ngân hàng mở khi hồ sơ được duyệt.</p>
          ) : (
            linkForm
          )}
        </div>
      )}
    </section>
  );
}

function kycSubmitError(err: unknown): string {
  if (err instanceof ApiError) {
    if (err.code === "DUPLICATE_IDENTITY") return "Số giấy tờ này đã gắn với tài khoản khác.";
    if (err.code === "APPLICATION_PENDING") return "Hồ sơ đang được xét duyệt.";
    if (err.code === "KYC_DISABLED") return "Sổ này chưa nhận hồ sơ định danh.";
    if (err.code === "KYC_UNREADABLE") return "Hồ sơ đã lưu không giải mã được. Nhập lại rồi nộp.";
    if (err.code === "UNAUTHENTICATED" || err.status === 401) return "Phiên đã hết. Đăng nhập lại.";
  }
  return "Hồ sơ chưa đủ hoặc không đúng mẫu.";
}

function ReadOnlyProfile({ app }: { app: Application }) {
  const entries = Object.entries(app.fields);
  return (
    <div className="mt-3 grid gap-3 text-sm sm:grid-cols-2">
      <p className="text-text sm:col-span-2">{partyKindLabel(app.party_kind)}</p>
      {entries.map(([key, value]) => (
        <p key={key} className="text-text">
          <span className="text-text-dim">{FIELD_LABELS[key] ?? key}. </span>
          {SENSITIVE.has(key) ? maskId(value) : value}
        </p>
      ))}
      {app.beneficial_owners.map((owner, index) => (
        <p key={index} className="text-text">
          <span className="text-text-dim">Chủ sở hữu hưởng lợi. </span>
          {owner.full_name} · {maskId(owner.id_number)}
        </p>
      ))}
      {app.documents.map((doc) => (
        <div key={doc.document_id} className="rounded-md bg-surface-2 p-3 sm:col-span-2">
          <p className="text-text">{documentLabel(doc.kind)}</p>
          <p className="mt-1 text-text-dim">{maskId(doc.plaintext_sha256)}</p>
          <div className="mt-2 h-8 rounded bg-line" aria-hidden />
        </div>
      ))}
    </div>
  );
}
