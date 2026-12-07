"use client";

import { useEffect, useState } from "react";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";

type PartyKind = "vn_individual" | "foreign_individual" | "vn_organization" | "foreign_organization";

const KINDS: { value: PartyKind; label: string }[] = [
  { value: "vn_individual", label: "Cá nhân Việt Nam" },
  { value: "foreign_individual", label: "Cá nhân nước ngoài" },
  { value: "vn_organization", label: "Tổ chức Việt Nam" },
  { value: "foreign_organization", label: "Tổ chức nước ngoài" },
];

const DOC_KINDS: Record<PartyKind, string[]> = {
  vn_individual: ["id_front", "id_back", "face"],
  foreign_individual: ["passport"],
  vn_organization: ["registration", "resolution"],
  foreign_organization: ["registration", "resolution"],
};

interface KycFormProps {
  status: string | null;
  onStatus: (status: string) => void;
}

export function KycForm({ status, onStatus }: KycFormProps) {
  const client = useExchangeClient();
  const [kind, setKind] = useState<PartyKind>("vn_individual");
  const [fields, setFields] = useState<Record<string, string>>({ nationality: "VN" });
  const [docs, setDocs] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const app = await client.rest.getKycApplication();
        if (!cancelled) onStatus(app.status);
      } catch {
        // internal venue: KYC disabled
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [client, onStatus]);

  if (!status || status === "approved") return null;

  if (status === "in_review") {
    return (
      <div className="mb-3 rounded border border-border/60 bg-muted/30 p-3 text-xs text-muted-foreground">
        Hồ sơ đang chờ duyệt. Chưa đặt được lệnh.
      </div>
    );
  }

  if (status !== "draft") {
    return (
      <div className="mb-3 rounded border border-border/60 bg-muted/30 p-3 text-xs text-muted-foreground">
        Trạng thái tài khoản: {status}. Không đặt lệnh mới được.
      </div>
    );
  }

  const setField = (key: string, value: string) => setFields((prev) => ({ ...prev, [key]: value }));

  const uploadDoc = async (docKind: string, file: File | null) => {
    if (!file) return;
    setError(null);
    setBusy(true);
    try {
      const uploaded = await client.rest.uploadKycDocument(docKind, file);
      setDocs((prev) => ({ ...prev, [docKind]: uploaded.document_id }));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Upload failed");
    } finally {
      setBusy(false);
    }
  };

  const submit = async () => {
    setError(null);
    setBusy(true);
    try {
      const document_ids = DOC_KINDS[kind].map((k) => docs[k]).filter(Boolean);
      const result = await client.rest.submitKycApplication({
        party_kind: kind,
        ...fields,
        document_ids,
        beneficial_owners: [],
      });
      onStatus(result.status);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Submit failed");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mb-3 space-y-2 rounded border border-border/60 bg-card p-3 text-xs">
      <div className="font-semibold uppercase tracking-wide text-muted-foreground">Định danh</div>
      <select
        className="w-full rounded border border-border bg-background px-2 py-1"
        value={kind}
        onChange={(e) => {
          setKind(e.target.value as PartyKind);
          setDocs({});
        }}
      >
        {KINDS.map((item) => (
          <option key={item.value} value={item.value}>
            {item.label}
          </option>
        ))}
      </select>

      {kind === "vn_individual" && (
        <>
          <Field label="Họ tên" value={fields.full_name} onChange={(v) => setField("full_name", v)} />
          <Field label="Ngày sinh (YYYY-MM-DD)" value={fields.date_of_birth} onChange={(v) => setField("date_of_birth", v)} />
          <Field label="Quốc tịch" value={fields.nationality ?? "VN"} onChange={(v) => setField("nationality", v)} />
          <Field label="Địa chỉ" value={fields.address} onChange={(v) => setField("address", v)} />
          <Field label="CCCD (12 số)" value={fields.national_id} onChange={(v) => setField("national_id", v)} />
          <Field label="Điện thoại" value={fields.phone} onChange={(v) => setField("phone", v)} />
        </>
      )}

      {kind === "foreign_individual" && (
        <>
          <Field label="Full name" value={fields.full_name} onChange={(v) => setField("full_name", v)} />
          <Field label="Date of birth" value={fields.date_of_birth} onChange={(v) => setField("date_of_birth", v)} />
          <Field label="Nationality" value={fields.nationality} onChange={(v) => setField("nationality", v)} />
          <Field label="Address" value={fields.address} onChange={(v) => setField("address", v)} />
          <Field label="Passport" value={fields.passport_number} onChange={(v) => setField("passport_number", v)} />
          <Field label="Tax residency" value={fields.tax_residency} onChange={(v) => setField("tax_residency", v)} />
          <Field
            label="Dedicated account"
            value={fields.dedicated_account_ref}
            onChange={(v) => setField("dedicated_account_ref", v)}
          />
        </>
      )}

      {(kind === "vn_organization" || kind === "foreign_organization") && (
        <>
          <Field label="Legal name" value={fields.legal_name} onChange={(v) => setField("legal_name", v)} />
          <Field
            label="Registration number"
            value={fields.registration_number}
            onChange={(v) => setField("registration_number", v)}
          />
          <Field label="Address" value={fields.address} onChange={(v) => setField("address", v)} />
          <Field
            label="Representative"
            value={fields.representative_name}
            onChange={(v) => setField("representative_name", v)}
          />
          <Field
            label="Representative ID"
            value={fields.representative_id}
            onChange={(v) => setField("representative_id", v)}
          />
          {kind === "foreign_organization" && (
            <Field label="Tax residency" value={fields.tax_residency} onChange={(v) => setField("tax_residency", v)} />
          )}
        </>
      )}

      <div className="space-y-1">
        {DOC_KINDS[kind].map((docKind) => (
          <label key={docKind} className="block">
            <span className="text-muted-foreground">
              {docKind}
              {docs[docKind] ? " ✓" : ""}
            </span>
            <input
              type="file"
              accept="image/jpeg,image/png,application/pdf"
              className="mt-1 block w-full"
              onChange={(e) => uploadDoc(docKind, e.target.files?.[0] ?? null)}
            />
          </label>
        ))}
      </div>

      {error && <div className="text-destructive">{error}</div>}
      <button
        type="button"
        disabled={busy}
        onClick={submit}
        className="w-full rounded bg-primary px-2 py-1.5 font-medium text-primary-foreground disabled:opacity-50"
      >
        {busy ? "Đang gửi…" : "Nộp hồ sơ"}
      </button>
    </div>
  );
}

function Field({
  label,
  value,
  onChange,
}: {
  label: string;
  value?: string;
  onChange: (value: string) => void;
}) {
  return (
    <label className="block">
      <span className="text-muted-foreground">{label}</span>
      <input
        className="mt-1 w-full rounded border border-border bg-background px-2 py-1"
        value={value ?? ""}
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  );
}
