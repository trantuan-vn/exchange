"use client";

import { useEffect, useMemo, useState } from "react";
import { ChevronLeft, ChevronRight, FileText, Maximize2, X } from "lucide-react";
import { useI18n } from "@/lib/i18n";
import { loadStaff } from "@/lib/ops";
import { cn } from "@/lib/utils";

export type DossierDocument = {
  id?: string;
  kind?: string;
  content_type?: string;
  bytes_base64?: string;
};

export type DossierView = {
  documents: DossierDocument[];
  fields?: Record<string, string> | null;
  beneficial_owners?: Array<{
    full_name: string;
    id_kind?: string;
    id_number: string;
    nationality?: string | null;
  }> | null;
};

const FIELD_LABELS: Record<string, { vi: string; en: string }> = {
  full_name: { vi: "Họ tên", en: "Full name" },
  date_of_birth: { vi: "Ngày sinh", en: "Date of birth" },
  nationality: { vi: "Quốc tịch", en: "Nationality" },
  address: { vi: "Địa chỉ", en: "Address" },
  national_id: { vi: "Số định danh", en: "National ID" },
  phone: { vi: "Điện thoại", en: "Phone" },
  passport_number: { vi: "Số hộ chiếu", en: "Passport" },
  tax_residency: { vi: "Nơi cư trú thuế", en: "Tax residency" },
  dedicated_account_ref: { vi: "Tài khoản chuyên dùng", en: "Dedicated account" },
  legal_name: { vi: "Tên pháp lý", en: "Legal name" },
  registration_number: { vi: "Số đăng ký", en: "Registration number" },
  representative_name: { vi: "Người đại diện", en: "Representative" },
  representative_id: { vi: "Giấy tờ người đại diện", en: "Representative ID" },
};

const DOC_LABELS: Record<string, { vi: string; en: string }> = {
  id_front: { vi: "Mặt trước giấy tờ", en: "ID front" },
  id_back: { vi: "Mặt sau giấy tờ", en: "ID back" },
  face: { vi: "Ảnh khuôn mặt", en: "Face photo" },
  passport: { vi: "Hộ chiếu", en: "Passport" },
  registration: { vi: "Giấy đăng ký", en: "Registration" },
  resolution: { vi: "Nghị quyết ủy quyền", en: "Resolution" },
};

const DOC_ORDER = ["id_front", "id_back", "face", "passport", "registration", "resolution"];

function blobUrl(base64: string, type: string): string {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return URL.createObjectURL(new Blob([bytes], { type }));
}

function displayField(key: string, value: string): string {
  if (key === "date_of_birth") {
    const match = value.match(/^(\d{4})-(\d{2})-(\d{2})$/);
    if (match) return `${match[3]}/${match[2]}/${match[1]}`;
  }
  return value;
}

function docLabel(kind: string | undefined, locale: "vi" | "en"): string {
  return DOC_LABELS[kind ?? ""]?.[locale] ?? kind ?? "";
}

function isPdf(document: DossierDocument): boolean {
  return document.content_type === "application/pdf";
}

function previewSrc(url: string, pdf: boolean): string {
  return pdf ? `${url}#toolbar=0&navpanes=0&scrollbar=1&view=FitH` : url;
}

export function DossierViewer({ view }: { view: DossierView }) {
  const { t, locale } = useI18n();
  const staff = loadStaff();
  const when = new Date().toLocaleString(locale === "en" ? "en-GB" : "vi-VN");
  const [urls, setUrls] = useState<Record<string, string>>({});
  const [activeId, setActiveId] = useState<string | null>(null);
  const [lightbox, setLightbox] = useState(false);

  const documents = useMemo(() => {
    return [...view.documents].sort((left, right) => {
      const leftRank = DOC_ORDER.indexOf(left.kind ?? "");
      const rightRank = DOC_ORDER.indexOf(right.kind ?? "");
      return (leftRank === -1 ? 99 : leftRank) - (rightRank === -1 ? 99 : rightRank);
    });
  }, [view.documents]);

  useEffect(() => {
    const next: Record<string, string> = {};
    for (const document of view.documents) {
      if (!document.id || !document.bytes_base64) continue;
      try {
        next[document.id] = blobUrl(document.bytes_base64, document.content_type || "application/octet-stream");
      } catch {
        /* leave the card in the missing-file state */
      }
    }
    setUrls(next);
    return () => {
      for (const url of Object.values(next)) URL.revokeObjectURL(url);
    };
  }, [view.documents]);

  useEffect(() => {
    setActiveId((current) => {
      if (current && documents.some((document) => document.id === current)) return current;
      return documents[0]?.id ?? null;
    });
  }, [documents]);

  const fields = Object.entries(view.fields ?? {});
  const activeIndex = Math.max(
    0,
    documents.findIndex((document) => document.id === activeId)
  );
  const active = documents[activeIndex] ?? null;
  const activeUrl = active?.id ? urls[active.id] : undefined;

  function step(delta: number) {
    if (documents.length === 0) return;
    const next = (activeIndex + delta + documents.length) % documents.length;
    setActiveId(documents[next]?.id ?? null);
  }

  useEffect(() => {
    if (!lightbox) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopImmediatePropagation();
        setLightbox(false);
      }
      if (event.key === "ArrowLeft") step(-1);
      if (event.key === "ArrowRight") step(1);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [lightbox, activeIndex, documents]);

  return (
    <div className="space-y-4">
      {fields.length > 0 && (
        <section className="rounded-lg border border-line bg-canvas p-4">
          <p className="text-xs uppercase tracking-wide text-text-dim">{t("account.fields")}</p>
          <dl className="mt-3 grid gap-x-6 gap-y-3 text-sm sm:grid-cols-2">
            {fields.map(([key, value]) => (
              <div key={key} className="min-w-0">
                <dt className="text-xs text-text-dim">{FIELD_LABELS[key]?.[locale] ?? key}</dt>
                <dd className="truncate text-text">{displayField(key, value)}</dd>
              </div>
            ))}
          </dl>
        </section>
      )}
      {(view.beneficial_owners ?? []).length > 0 && (
        <section className="rounded-lg border border-line bg-canvas p-4">
          <p className="text-xs uppercase tracking-wide text-text-dim">{t("account.owner")}</p>
          <ul className="mt-3 space-y-2 text-sm">
            {(view.beneficial_owners ?? []).map((owner, index) => (
              <li key={`${owner.full_name}-${index}`}>
                {owner.full_name} · {owner.id_number}
                {owner.nationality ? ` · ${owner.nationality}` : ""}
              </li>
            ))}
          </ul>
        </section>
      )}
      {documents.length > 0 && (
        <section className="overflow-hidden rounded-lg border border-line bg-canvas">
          <div className="flex items-center justify-between gap-3 border-b border-line px-4 py-3">
            <div>
              <p className="text-xs uppercase tracking-wide text-text-dim">{t("account.docs")}</p>
              <p className="text-sm text-text">
                {active ? docLabel(active.kind, locale) : t("account.docs")}
                <span className="ml-2 text-xs text-text-dim">
                  {activeIndex + 1}/{documents.length}
                </span>
              </p>
            </div>
            <div className="flex items-center gap-1">
              <button
                type="button"
                className="inline-flex h-8 w-8 items-center justify-center rounded-md text-text-dim hover:bg-surface-2 hover:text-text"
                onClick={() => step(-1)}
                aria-label={t("account.prevDoc")}
              >
                <ChevronLeft className="h-4 w-4" />
              </button>
              <button
                type="button"
                className="inline-flex h-8 w-8 items-center justify-center rounded-md text-text-dim hover:bg-surface-2 hover:text-text"
                onClick={() => step(1)}
                aria-label={t("account.nextDoc")}
              >
                <ChevronRight className="h-4 w-4" />
              </button>
              {activeUrl ? (
                <button
                  type="button"
                  className="inline-flex h-8 items-center gap-1.5 rounded-md px-2 text-xs text-brand hover:bg-surface-2"
                  onClick={() => setLightbox(true)}
                >
                  <Maximize2 className="h-3.5 w-3.5" />
                  {t("account.openDoc")}
                </button>
              ) : null}
            </div>
          </div>
          <div className="grid lg:grid-cols-[148px_minmax(0,1fr)]">
            <div className="flex gap-2 overflow-x-auto border-b border-line p-3 lg:flex-col lg:overflow-visible lg:border-b-0 lg:border-r">
              {documents.map((document) => {
                const url = document.id ? urls[document.id] : undefined;
                const selected = document.id === active?.id;
                const label = docLabel(document.kind, locale);
                return (
                  <button
                    key={document.id ?? label}
                    type="button"
                    onClick={() => setActiveId(document.id ?? null)}
                    className={cn(
                      "w-[132px] shrink-0 overflow-hidden rounded-md border text-left lg:w-full",
                      selected ? "border-brand bg-surface-2" : "border-line bg-surface hover:border-text-dim"
                    )}
                  >
                    <span className="relative block h-20 bg-black/30">
                      {!url ? (
                        <span className="flex h-full items-center justify-center px-2 text-center text-[11px] text-danger">
                          {t("account.docMissing")}
                        </span>
                      ) : isPdf(document) ? (
                        <span className="flex h-full flex-col items-center justify-center gap-1 text-text-dim">
                          <FileText className="h-5 w-5" />
                          <span className="text-[10px] uppercase tracking-wide">{t("account.docPdf")}</span>
                        </span>
                      ) : (
                        <img alt="" src={url} className="h-full w-full object-cover" />
                      )}
                    </span>
                    <span className="block truncate px-2 py-1.5 text-[11px] text-text">{label}</span>
                  </button>
                );
              })}
            </div>
            <div className="relative min-h-[420px] bg-[#0a0c0b]">
              {!active ? null : !activeUrl ? (
                <p className="p-4 text-sm text-danger">{t("account.docMissing")}</p>
              ) : isPdf(active) ? (
                <iframe
                  title={docLabel(active.kind, locale)}
                  src={previewSrc(activeUrl, true)}
                  className="h-[420px] w-full bg-white lg:h-[520px]"
                />
              ) : (
                <button
                  type="button"
                  className="relative block h-[420px] w-full lg:h-[520px]"
                  onClick={() => setLightbox(true)}
                >
                  <img alt={docLabel(active.kind, locale)} src={activeUrl} className="h-full w-full object-contain" />
                </button>
              )}
              {activeUrl ? <Watermark name={staff?.display_name} when={when} /> : null}
            </div>
          </div>
        </section>
      )}
      {lightbox && active && activeUrl ? (
        <div className="fixed inset-0 z-50 flex flex-col bg-black/80 p-4" onClick={() => setLightbox(false)}>
          <div
            className="mx-auto flex h-full w-full max-w-6xl flex-col overflow-hidden rounded-lg border border-line bg-surface"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="flex items-center justify-between border-b border-line px-4 py-2">
              <p className="text-sm">
                {docLabel(active.kind, locale)}
                <span className="ml-2 text-xs text-text-dim">
                  {activeIndex + 1}/{documents.length}
                </span>
              </p>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  className="inline-flex h-8 w-8 items-center justify-center rounded-md hover:bg-surface-2"
                  onClick={() => step(-1)}
                >
                  <ChevronLeft className="h-4 w-4" />
                </button>
                <button
                  type="button"
                  className="inline-flex h-8 w-8 items-center justify-center rounded-md hover:bg-surface-2"
                  onClick={() => step(1)}
                >
                  <ChevronRight className="h-4 w-4" />
                </button>
                <button
                  type="button"
                  className="inline-flex h-8 w-8 items-center justify-center rounded-md hover:bg-surface-2"
                  onClick={() => setLightbox(false)}
                >
                  <X className="h-4 w-4" />
                  <span className="sr-only">{t("account.closeDoc")}</span>
                </button>
              </div>
            </div>
            <div className="relative min-h-0 flex-1 bg-[#0a0c0b]">
              {isPdf(active) ? (
                <iframe
                  title={docLabel(active.kind, locale)}
                  src={previewSrc(activeUrl, true)}
                  className="h-full w-full bg-white"
                />
              ) : (
                <img alt={docLabel(active.kind, locale)} src={activeUrl} className="h-full w-full object-contain" />
              )}
              <Watermark name={staff?.display_name} when={when} />
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

function Watermark({ name, when }: { name?: string; when: string }) {
  const stamp = [name, when].filter(Boolean).join(" · ");
  if (!stamp) return null;
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      <div className="absolute inset-[-30%] grid rotate-[-18deg] grid-cols-2 gap-x-16 gap-y-20 text-[11px] text-warn/35 sm:grid-cols-3">
        {Array.from({ length: 12 }, (_, index) => (
          <span key={index} className="whitespace-nowrap">
            {stamp}
          </span>
        ))}
      </div>
    </div>
  );
}
