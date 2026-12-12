"use client";

import { useEffect, useState } from "react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { endSession } from "@/lib/session";
import { formatWhenTime, maskId, shortenAddress, shortenName } from "@/lib/money";
import {
  PARTY_KINDS,
  accountSentence,
  documentLabel,
  isForeignParty,
  partyKindLabel,
  type PartyKind,
} from "@/lib/labels";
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

type Owner = {
  full_name: string;
  id_kind: "national_id" | "passport";
  id_number: string;
  nationality: string;
};

type Application = {
  status: string;
  party_kind: string | null;
  submitted_at: string | null;
  fields: Record<string, string>;
  beneficial_owners: Owner[];
  documents: Doc[];
};

const DOC_KINDS: Record<PartyKind, string[]> = {
  vn_individual: ["id_front", "id_back", "face"],
  foreign_individual: ["passport"],
  vn_organization: ["registration", "resolution"],
  foreign_organization: ["registration", "resolution"],
};

const SENSITIVE = new Set(["national_id", "passport_number", "representative_id"]);

const FIELD_LABELS: Record<string, string> = {
  full_name: "Họ tên",
  date_of_birth: "Ngày sinh",
  nationality: "Quốc tịch",
  address: "Địa chỉ",
  national_id: "Số định danh",
  phone: "Điện thoại",
  passport_number: "Số hộ chiếu",
  tax_residency: "Nơi cư trú thuế",
  dedicated_account_ref: "Tài khoản chuyên dùng",
  legal_name: "Tên pháp lý",
  registration_number: "Số đăng ký",
  representative_name: "Người đại diện",
  representative_id: "Giấy tờ người đại diện",
};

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
  const [kind, setKind] = useState<PartyKind>("vn_individual");
  const [fields, setFields] = useState<Record<string, string>>({ nationality: "VN" });
  const [docs, setDocs] = useState<Record<string, string>>({});
  const [owners, setOwners] = useState<Owner[]>([
    { full_name: "", id_kind: "national_id", id_number: "", nationality: "VN" },
  ]);
  const [busy, setBusy] = useState(false);
  const [exportVenue, setExportVenue] = useState("");
  const [exportNote, setExportNote] = useState<string | null>(null);

  const load = async () => {
    const next = await client.rest.getKycApplication();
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
      fields: next.fields,
      beneficial_owners: next.beneficial_owners.map((owner) => ({
        full_name: owner.full_name,
        id_kind: owner.id_kind,
        id_number: owner.id_number,
        nationality: owner.nationality ?? "",
      })),
      documents: next.documents,
    });
  };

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
      const disabled = err instanceof ApiError && (err.code === "KYC_DISABLED" || err.status === 503);
      if (disabled) {
        setKycOff(true);
        setError(null);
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
              <span className="num">{userAddress.startsWith("passkey:") ? t("auth.account") : shortenAddress(userAddress)}</span>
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

  if (!app) {
    return <p className="text-sm text-text-dim">{error ?? t("account.reading")}</p>;
  }

  const readOnly = app.status !== "draft";
  const when = formatWhenTime(app.submitted_at);

  return (
    <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1.15fr)_minmax(20rem,0.85fr)]">
      <section className="rounded-lg border border-line bg-surface p-4 md:p-5 xl:col-span-2">
        <h2 className="text-sm text-text-dim">Chuyển hồ sơ</h2>
        <p className="mt-2 text-sm text-text">Gói xuất không chứa số dư, phiên, hay khóa API.</p>
        <form
          className="mt-3 flex flex-wrap items-end gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            const token = client.rest.getSessionToken();
            if (!token || exportVenue.trim().length < 2) return;
            const statement = "identity-only";
            const bytes = new TextEncoder().encode(statement);
            crypto.subtle.digest("SHA-256", bytes).then(async (digest) => {
              const hash = [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
              const response = await fetch(`${getApiUrl()}/api/kyc/export-consent`, {
                method: "POST",
                headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
                body: JSON.stringify({ destination_venue: exportVenue.trim(), statement_sha256: hash }),
              });
              setExportNote(response.ok ? "Đã ghi đồng ý. Gói không có số dư." : "Chưa ghi được đồng ý.");
            });
          }}
        >
          <label className="text-xs text-text-dim">
            Sổ đích
            <input
              className="mt-1 h-9 rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
              value={exportVenue}
              onChange={(event) => setExportVenue(event.target.value)}
            />
          </label>
          <button type="submit" className="h-9 rounded-md bg-surface-2 px-3 text-sm text-text">
            Đồng ý xuất
          </button>
        </form>
        {exportNote ? <p className="mt-2 text-sm text-text-dim">{exportNote}</p> : null}
      </section>
      <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
        <h2 className="text-sm text-text-dim">Hồ sơ</h2>
        {readOnly ? (
          <ReadOnlyProfile app={app} />
        ) : (
          <form
            className="mt-3 grid gap-3 sm:grid-cols-2"
            onSubmit={(event) => {
              event.preventDefault();
              void submit();
            }}
          >
            <label className="block text-xs text-text-dim">
              Loại chủ thể
              <select
                className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
                value={kind}
                onChange={(event) => {
                  setKind(event.target.value as PartyKind);
                  setDocs({});
                }}
              >
                {PARTY_KINDS.map((item) => (
                  <option key={item.value} value={item.value}>
                    {item.label}
                  </option>
                ))}
              </select>
            </label>
            {fieldsFor(kind).map((key) => (
              <label key={key} className="block text-xs text-text-dim">
                {FIELD_LABELS[key]}
                <input
                  className="mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
                  value={fields[key] ?? ""}
                  onChange={(event) => setFields((prev) => ({ ...prev, [key]: event.target.value }))}
                />
              </label>
            ))}
            {(kind === "vn_organization" || kind === "foreign_organization") && (
              <div className="sm:col-span-2">
                <OwnerFields owners={owners} onChange={setOwners} foreign={kind === "foreign_organization"} />
              </div>
            )}
            <div className="space-y-2 sm:col-span-2">
              {DOC_KINDS[kind].map((docKind) => (
                <label key={docKind} className="block text-xs text-text-dim">
                  {documentLabel(docKind)}
                  {docs[docKind] ? " · đã tải lên" : ""}
                  <input
                    type="file"
                    accept="image/jpeg,image/png,application/pdf"
                    className="mt-1 block w-full text-sm"
                    onChange={(event) => void upload(docKind, event.target.files?.[0] ?? null)}
                  />
                </label>
              ))}
            </div>
            {error && <p className="text-sm text-danger sm:col-span-2">{error}</p>}
            <button
              type="submit"
              disabled={busy}
              className="h-9 justify-self-start rounded-md bg-surface-2 px-3 text-sm text-text disabled:opacity-50 sm:col-span-2"
            >
              {busy ? "Đang gửi" : "Nộp hồ sơ"}
            </button>
          </form>
        )}
      </section>

      <div className="grid gap-4">
        <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
          <h2 className="text-sm text-text-dim">Trạng thái</h2>
          <p className="mt-2 text-sm text-text">
            {accountSentence(app.status)} <span className="text-text-dim">{app.status}</span>
          </p>
          {when && <p className="mt-1 text-sm text-text-dim">Nộp lúc {when}</p>}
          <button type="button" className="mt-3 text-sm text-brand" onClick={signOut}>
            Thoát
          </button>
        </section>
        <BankCard app={app} />
        <section className="rounded-lg border border-line bg-surface p-4 md:p-5">
          <h2 className="text-sm text-text-dim">Thiết bị</h2>
          <p className="mt-2 text-sm text-text">Máy chủ chưa trả danh sách thiết bị.</p>
        </section>
      </div>
    </div>
  );

  async function upload(docKind: string, file: File | null) {
    if (!file) return;
    setError(null);
    setBusy(true);
    try {
      const uploaded = await client.rest.uploadKycDocument(docKind, file);
      setDocs((prev) => ({ ...prev, [docKind]: uploaded.document_id }));
    } catch {
      setError("Tệp không được nhận. Chỉ JPEG, PNG hoặc PDF.");
    } finally {
      setBusy(false);
    }
  }

  async function submit() {
    setError(null);
    setBusy(true);
    try {
      const document_ids = DOC_KINDS[kind].map((item) => docs[item]).filter(Boolean);
      const organization = kind === "vn_organization" || kind === "foreign_organization";
      await client.rest.submitKycApplication({
        party_kind: kind,
        ...fields,
        document_ids,
        beneficial_owners: organization
          ? owners.map((owner) => ({
              ...owner,
              id_kind: kind === "foreign_organization" ? "passport" : owner.id_kind,
            }))
          : [],
      });
      await load();
      toast.success("Đã nộp hồ sơ");
    } catch {
      setError("Hồ sơ chưa đủ hoặc không đúng mẫu.");
    } finally {
      setBusy(false);
    }
  }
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
      setAccounts((prev) => [...(prev ?? []), row]);
      setNumber("");
      toast.success(`Đã liên kết tài khoản ••••${row.last4}`);
    } catch (error) {
      setFormError(transferError(error, "Không liên kết được tài khoản."));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="rounded-lg border border-line bg-surface p-4">
      <h2 className="text-sm text-text-dim">Ngân hàng</h2>
      {problem ? (
        <p className="mt-2 text-sm text-text">{problem}</p>
      ) : accounts === null ? (
        <p className="mt-2 text-sm text-text-dim">Đang đọc tài khoản ngân hàng.</p>
      ) : foreign || dedicated ? (
        <div className="mt-2 space-y-2 text-sm">
          {dedicated ? (
            <p className="text-text">
              Tài khoản chuyên dùng <span className="num">••••{dedicated.last4}</span>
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
                  <span className="num">••••{row.last4}</span>
                  <span className="text-text-dim"> · {row.bank_code}</span>
                </li>
              ))}
            </ul>
          )}
          {!approved ? (
            <p className="text-sm text-text-dim">Liên kết ngân hàng mở khi hồ sơ được duyệt.</p>
          ) : (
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
          )}
        </div>
      )}
    </section>
  );
}

function fieldsFor(kind: PartyKind): string[] {
  switch (kind) {
    case "vn_individual":
      return ["full_name", "date_of_birth", "nationality", "address", "national_id", "phone"];
    case "foreign_individual":
      return [
        "full_name",
        "date_of_birth",
        "nationality",
        "address",
        "passport_number",
        "tax_residency",
        "dedicated_account_ref",
      ];
    case "vn_organization":
      return ["legal_name", "registration_number", "address", "representative_name", "representative_id"];
    case "foreign_organization":
      return [
        "legal_name",
        "registration_number",
        "address",
        "tax_residency",
        "representative_name",
        "representative_id",
      ];
  }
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

function OwnerFields({
  owners,
  onChange,
  foreign,
}: {
  owners: Owner[];
  onChange: (owners: Owner[]) => void;
  foreign: boolean;
}) {
  const owner = owners[0] ?? { full_name: "", id_kind: "national_id" as const, id_number: "", nationality: "VN" };
  const set = (patch: Partial<Owner>) => onChange([{ ...owner, ...patch }]);
  return (
    <div className="space-y-2 rounded-md border border-line p-3">
      <p className="text-xs text-text-dim">Chủ sở hữu hưởng lợi</p>
      <input
        className="h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm"
        placeholder="Họ tên"
        value={owner.full_name}
        onChange={(event) => set({ full_name: event.target.value })}
      />
      <select
        className="h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm"
        value={foreign ? "passport" : owner.id_kind}
        onChange={(event) => set({ id_kind: event.target.value as Owner["id_kind"] })}
      >
        {!foreign && <option value="national_id">Căn cước</option>}
        <option value="passport">Hộ chiếu</option>
      </select>
      <input
        className="h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm"
        placeholder="Số giấy tờ"
        value={owner.id_number}
        onChange={(event) => set({ id_number: event.target.value })}
      />
      {(foreign || owner.id_kind === "passport") && (
        <input
          className="h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm"
          placeholder="Quốc tịch (mã 2 chữ)"
          value={owner.nationality}
          onChange={(event) => set({ nationality: event.target.value })}
        />
      )}
    </div>
  );
}
