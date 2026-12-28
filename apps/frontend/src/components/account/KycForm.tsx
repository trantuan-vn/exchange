"use client";

import { useState } from "react";
import { BirthDateField } from "@/components/account/BirthDateField";
import { PARTY_KINDS, documentLabel, partyKindLabel, type PartyKind } from "@/lib/labels";
import {
  COUNTRIES,
  DOCUMENT_HINTS,
  DOC_KINDS,
  FIELD_LABELS,
  compactPassport,
  compactPhone,
  digitsOnly,
  fieldsFor,
  firstError,
  prepareKycFields,
  validateKycDraft,
  type Owner,
} from "@/lib/kyc-form";
import { cn } from "@/lib/utils";

const inputClass =
  "mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text outline-none focus-visible:border-brand";

const COUNTRY_OPTIONS = [
  COUNTRIES[0],
  ...COUNTRIES.slice(1).sort((left, right) => left.name.localeCompare(right.name, "vi")),
].filter((item): item is { code: string; name: string } => Boolean(item));

type Props = {
  kind: PartyKind;
  fields: Record<string, string>;
  docs: Record<string, string>;
  previews: Record<string, { url: string; type: string; name: string }>;
  owners: Owner[];
  busy: boolean;
  formError: string | null;
  onKindChange: (kind: PartyKind) => void;
  onFieldsChange: (fields: Record<string, string>) => void;
  onOwnersChange: (owners: Owner[]) => void;
  onUpload: (docKind: string, file: File | null) => void;
  onSubmit: (fields: Record<string, string>, owners: Owner[]) => void;
  onCancel?: () => void;
  editingApproved?: boolean;
};

export function KycForm({
  kind,
  fields,
  docs,
  previews,
  owners,
  busy,
  formError,
  onKindChange,
  onFieldsChange,
  onOwnersChange,
  onUpload,
  onSubmit,
  onCancel,
  editingApproved = false,
}: Props) {
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [preview, setPreview] = useState<{ fields: Record<string, string>; owners: Owner[] } | null>(null);
  const organization = kind === "vn_organization" || kind === "foreign_organization";

  const setField = (key: string, value: string) => {
    onFieldsChange({ ...fields, [key]: value });
    setErrors((prev) => {
      if (!prev[key]) return prev;
      const next = { ...prev };
      delete next[key];
      return next;
    });
  };

  if (preview) {
    return (
      <KycPreview
        kind={kind}
        fields={preview.fields}
        owners={preview.owners}
        docs={docs}
        previews={previews}
        busy={busy}
        formError={formError}
        onBack={() => setPreview(null)}
        onConfirm={() => onSubmit(preview.fields, preview.owners)}
      />
    );
  }

  return (
    <form
      className="mt-3 grid gap-3 sm:grid-cols-2"
      onSubmit={(event) => {
        event.preventDefault();
        const prepared = prepareKycFields(kind, fields);
        const nextErrors = validateKycDraft(kind, prepared, docs, owners);
        setErrors(nextErrors);
        if (firstError(nextErrors)) return;
        setPreview({ fields: prepared, owners });
      }}
    >
      <p className="text-xs text-text-dim sm:col-span-2">
        {editingApproved
          ? "Sửa các ô bên dưới. Hồ sơ đã duyệt vẫn giữ nguyên cho đến khi bạn nộp lại. Cần tải lại giấy tờ trước khi nộp."
          : "Điền đúng giấy tờ. Ngày sinh gõ dạng ngày/tháng/năm, hoặc chọn trên lịch. Số căn cước gồm 12 chữ số."}
      </p>
      <label className="block text-xs text-text-dim">
        Loại chủ thể
        <select className={inputClass} value={kind} onChange={(event) => onKindChange(event.target.value as PartyKind)}>
          {PARTY_KINDS.map((item) => (
            <option key={item.value} value={item.value}>
              {item.label}
            </option>
          ))}
        </select>
      </label>
      {fieldsFor(kind).map((key) => (
        <Field key={key} field={key} kind={kind} value={fields[key] ?? ""} error={errors[key]} onChange={setField} />
      ))}
      {organization && (
        <div className="sm:col-span-2">
          <OwnerFields
            owners={owners}
            errors={errors}
            foreign={kind === "foreign_organization"}
            onChange={onOwnersChange}
          />
        </div>
      )}
      <div className="space-y-2 sm:col-span-2">
        <p className="text-xs text-text-dim">Giấy tờ tải lên, tối đa 8 MB mỗi tệp.</p>
        {DOC_KINDS[kind].map((docKind) => (
          <div
            key={docKind}
            className={cn(
              "rounded-md border p-3",
              errors[`doc.${docKind}`] && (!docs[docKind] || errors[`doc.${docKind}`] === "Tệp tối đa 8 MB.")
                ? "border-danger"
                : "border-line"
            )}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-sm text-text">{documentLabel(docKind)}</p>
              <p className={cn("text-xs", docs[docKind] ? "text-ok" : "text-text-dim")}>
                {docs[docKind] ? "Đã tải lên" : "Chưa tải"}
              </p>
            </div>
            <p className="mt-1 text-[11px] text-text-dim">{DOCUMENT_HINTS[docKind]}</p>
            <label className="mt-2 inline-flex h-9 cursor-pointer items-center rounded-md bg-surface-2 px-3 text-sm text-text">
              {docs[docKind] ? "Chọn tệp khác" : "Chọn tệp"}
              <input
                type="file"
                accept="image/jpeg,image/png,application/pdf"
                className="sr-only"
                onChange={(event) => {
                  const file = event.target.files?.[0] ?? null;
                  event.target.value = "";
                  if (!file) return;
                  if (file.size > 8 * 1024 * 1024) {
                    setErrors((prev) => ({ ...prev, [`doc.${docKind}`]: "Tệp tối đa 8 MB." }));
                    return;
                  }
                  onUpload(docKind, file);
                }}
              />
            </label>
            {errors[`doc.${docKind}`] && (!docs[docKind] || errors[`doc.${docKind}`] === "Tệp tối đa 8 MB.") ? (
              <p className="mt-2 text-xs text-danger">{errors[`doc.${docKind}`]}</p>
            ) : null}
          </div>
        ))}
      </div>
      {formError ? <p className="text-sm text-danger sm:col-span-2">{formError}</p> : null}
      <div className="flex flex-wrap gap-2 sm:col-span-2">
        <button
          type="submit"
          disabled={busy}
          className="h-9 rounded-md bg-surface-2 px-3 text-sm text-text disabled:opacity-50"
        >
          Xem lại hồ sơ
        </button>
        {onCancel ? (
          <button
            type="button"
            disabled={busy}
            className="h-9 rounded-md px-3 text-sm text-text-dim disabled:opacity-50"
            onClick={onCancel}
          >
            Giữ hồ sơ đã duyệt
          </button>
        ) : null}
      </div>
    </form>
  );
}

function Field({
  field,
  kind,
  value,
  error,
  onChange,
}: {
  field: string;
  kind: PartyKind;
  value: string;
  error?: string;
  onChange: (key: string, value: string) => void;
}) {
  const label = FIELD_LABELS[field] ?? field;
  const invalid = Boolean(error);
  const wide = field === "address";

  if (field === "date_of_birth") {
    return (
      <div className="block text-xs text-text-dim">
        <p>{label}</p>
        <BirthDateField value={value} invalid={invalid} onChange={(iso) => onChange(field, iso)} />
        {error ? (
          <p className="mt-1 text-xs text-danger">{error}</p>
        ) : (
          <p className="mt-1 text-[11px] text-text-dim">Ngày/tháng/năm</p>
        )}
      </div>
    );
  }

  if (field === "nationality" && kind === "vn_individual") {
    return (
      <label className="block text-xs text-text-dim">
        {label}
        <input className={inputClass} value="Việt Nam" readOnly />
      </label>
    );
  }

  if (field === "nationality" || field === "tax_residency") {
    const options =
      field === "nationality" && kind === "foreign_individual"
        ? COUNTRY_OPTIONS.filter((item) => item.code !== "VN")
        : COUNTRY_OPTIONS;
    return (
      <label className="block text-xs text-text-dim">
        {label}
        <select
          className={cn(inputClass, invalid && "border-danger")}
          value={value}
          onChange={(event) => onChange(field, event.target.value)}
        >
          <option value="">Chọn quốc gia</option>
          {options.map((item) => (
            <option key={item.code} value={item.code}>
              {item.name}
            </option>
          ))}
        </select>
        {error ? <p className="mt-1 text-xs text-danger">{error}</p> : null}
      </label>
    );
  }

  const hint =
    field === "national_id" || (field === "representative_id" && kind === "vn_organization")
      ? `${digitsOnly(value).length}/12 chữ số`
      : field === "phone"
        ? "Ví dụ 0912345678"
        : field === "passport_number" || (field === "representative_id" && kind === "foreign_organization")
          ? "6 đến 12 ký tự chữ và số"
          : field === "dedicated_account_ref"
            ? "Số tài khoản ngân hàng chuyên dùng"
            : null;

  return (
    <label className={cn("block text-xs text-text-dim", wide && "sm:col-span-2")}>
      {label}
      <input
        type={field === "phone" ? "tel" : "text"}
        inputMode={
          field === "national_id" || field === "phone" || (field === "representative_id" && kind === "vn_organization")
            ? "numeric"
            : undefined
        }
        autoComplete={
          field === "full_name" || field === "legal_name" || field === "representative_name"
            ? "name"
            : field === "phone"
              ? "tel"
              : field === "address"
                ? "street-address"
                : "off"
        }
        maxLength={
          field === "national_id" || (field === "representative_id" && kind === "vn_organization")
            ? 12
            : field === "phone"
              ? 16
              : field === "passport_number" || (field === "representative_id" && kind === "foreign_organization")
                ? 12
                : 256
        }
        placeholder={
          field === "national_id" || (field === "representative_id" && kind === "vn_organization")
            ? "012345678901"
            : field === "phone"
              ? "0912345678"
              : undefined
        }
        className={cn(inputClass, invalid && "border-danger")}
        value={value}
        onChange={(event) => {
          const raw = event.target.value;
          if (field === "national_id" || (field === "representative_id" && kind === "vn_organization")) {
            onChange(field, digitsOnly(raw).slice(0, 12));
            return;
          }
          if (field === "phone") {
            onChange(field, compactPhone(raw).slice(0, 16));
            return;
          }
          if (field === "passport_number" || (field === "representative_id" && kind === "foreign_organization")) {
            onChange(field, compactPassport(raw).slice(0, 12));
            return;
          }
          onChange(field, raw);
        }}
      />
      {error ? (
        <p className="mt-1 text-xs text-danger">{error}</p>
      ) : hint ? (
        <p className="mt-1 text-[11px] text-text-dim">{hint}</p>
      ) : null}
    </label>
  );
}

function OwnerFields({
  owners,
  errors,
  foreign,
  onChange,
}: {
  owners: Owner[];
  errors: Record<string, string>;
  foreign: boolean;
  onChange: (owners: Owner[]) => void;
}) {
  const owner = owners[0] ?? { full_name: "", id_kind: "national_id" as const, id_number: "", nationality: "VN" };
  const passport = foreign || owner.id_kind === "passport";
  const set = (patch: Partial<Owner>) => onChange([{ ...owner, ...patch }]);
  return (
    <div className="space-y-2 rounded-md border border-line p-3">
      <p className="text-xs text-text-dim">Chủ sở hữu hưởng lợi</p>
      <label className="block text-xs text-text-dim">
        Họ tên
        <input
          className={cn(inputClass, errors.owner_name && "border-danger")}
          value={owner.full_name}
          onChange={(event) => set({ full_name: event.target.value })}
        />
        {errors.owner_name ? <p className="mt-1 text-xs text-danger">{errors.owner_name}</p> : null}
      </label>
      {!foreign && (
        <label className="block text-xs text-text-dim">
          Loại giấy tờ
          <select
            className={inputClass}
            value={owner.id_kind}
            onChange={(event) =>
              set({
                id_kind: event.target.value as Owner["id_kind"],
                id_number: "",
                nationality: event.target.value === "national_id" ? "VN" : "",
              })
            }
          >
            <option value="national_id">Căn cước</option>
            <option value="passport">Hộ chiếu</option>
          </select>
        </label>
      )}
      <label className="block text-xs text-text-dim">
        Số giấy tờ
        <input
          className={cn(inputClass, errors.owner_id && "border-danger")}
          inputMode={passport ? "text" : "numeric"}
          maxLength={passport ? 12 : 12}
          value={owner.id_number}
          onChange={(event) =>
            set({
              id_number: passport
                ? compactPassport(event.target.value).slice(0, 12)
                : digitsOnly(event.target.value).slice(0, 12),
            })
          }
        />
        {errors.owner_id ? (
          <p className="mt-1 text-xs text-danger">{errors.owner_id}</p>
        ) : (
          <p className="mt-1 text-[11px] text-text-dim">
            {passport ? "6 đến 12 ký tự chữ và số" : `${digitsOnly(owner.id_number).length}/12 chữ số`}
          </p>
        )}
      </label>
      {passport && (
        <label className="block text-xs text-text-dim">
          Quốc tịch
          <select
            className={cn(inputClass, errors.owner_nationality && "border-danger")}
            value={owner.nationality}
            onChange={(event) => set({ nationality: event.target.value })}
          >
            <option value="">Chọn quốc gia</option>
            {COUNTRY_OPTIONS.map((item) => (
              <option key={item.code} value={item.code}>
                {item.name}
              </option>
            ))}
          </select>
          {errors.owner_nationality ? <p className="mt-1 text-xs text-danger">{errors.owner_nationality}</p> : null}
        </label>
      )}
    </div>
  );
}

function displayValue(key: string, value: string): string {
  if (key === "date_of_birth") {
    const match = value.match(/^(\d{4})-(\d{2})-(\d{2})$/);
    if (match) return `${match[3]}/${match[2]}/${match[1]}`;
  }
  if (key === "nationality" || key === "tax_residency") {
    return COUNTRIES.find((item) => item.code === value)?.name ?? value;
  }
  return value;
}

function KycPreview({
  kind,
  fields,
  owners,
  docs,
  previews,
  busy,
  formError,
  onBack,
  onConfirm,
}: {
  kind: PartyKind;
  fields: Record<string, string>;
  owners: Owner[];
  docs: Record<string, string>;
  previews: Record<string, { url: string; type: string; name: string }>;
  busy: boolean;
  formError: string | null;
  onBack: () => void;
  onConfirm: () => void;
}) {
  const organization = kind === "vn_organization" || kind === "foreign_organization";
  return (
    <div className="mt-3 space-y-4">
      <div>
        <h3 className="text-sm text-text">Kiểm tra hồ sơ trước khi nộp</h3>
        <p className="mt-1 text-xs text-text-dim">
          Đối chiếu thông tin và giấy tờ. Nộp xong thì hồ sơ chuyển sang chờ duyệt.
        </p>
      </div>
      <dl className="grid gap-3 text-sm sm:grid-cols-2">
        <div>
          <dt className="text-xs text-text-dim">Loại chủ thể</dt>
          <dd className="text-text">{partyKindLabel(kind)}</dd>
        </div>
        {fieldsFor(kind).map((key) => (
          <div key={key} className={key === "address" ? "sm:col-span-2" : undefined}>
            <dt className="text-xs text-text-dim">{FIELD_LABELS[key]}</dt>
            <dd className="text-text">{displayValue(key, fields[key] ?? "")}</dd>
          </div>
        ))}
      </dl>
      {organization && owners[0] ? (
        <p className="text-sm text-text">
          <span className="text-text-dim">Chủ sở hữu hưởng lợi. </span>
          {owners[0].full_name} · {owners[0].id_number}
        </p>
      ) : null}
      <div className="grid gap-3 sm:grid-cols-2">
        {DOC_KINDS[kind].map((docKind) => {
          const preview = previews[docKind];
          return (
            <div key={docKind} className="overflow-hidden rounded-md border border-line bg-canvas">
              <p className="border-b border-line px-3 py-2 text-sm text-text">
                {documentLabel(docKind)}
                {docs[docKind] ? " · đã tải lên" : ""}
              </p>
              {!preview ? (
                <p className="p-3 text-xs text-text-dim">Tệp đã lưu trên hồ sơ. Chọn lại nếu cần xem trước khi nộp.</p>
              ) : preview.type === "application/pdf" ? (
                <iframe title={documentLabel(docKind)} src={preview.url} className="h-64 w-full bg-white" />
              ) : (
                <img alt={documentLabel(docKind)} src={preview.url} className="max-h-64 w-full object-contain" />
              )}
            </div>
          );
        })}
      </div>
      {formError ? <p className="text-sm text-danger">{formError}</p> : null}
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          className="h-9 rounded-md bg-surface-2 px-3 text-sm text-text"
          onClick={onBack}
          disabled={busy}
        >
          Sửa lại
        </button>
        <button
          type="button"
          className="h-9 rounded-md bg-brand px-3 text-sm text-[#101412] disabled:opacity-50"
          onClick={onConfirm}
          disabled={busy}
        >
          {busy ? "Đang nộp" : "Nộp chính thức"}
        </button>
      </div>
    </div>
  );
}
