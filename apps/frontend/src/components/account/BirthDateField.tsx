"use client";

import { useEffect, useRef, useState } from "react";
import { Calendar, ChevronLeft, ChevronRight } from "lucide-react";
import { daysInMonth, isIsoDate, MONTHS } from "@/lib/kyc-form";
import { cn } from "@/lib/utils";

const WEEKDAYS = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];

function todayIso(): string {
  return new Date().toISOString().slice(0, 10);
}

function displayFromIso(value: string): string {
  const match = value.match(/^(\d{4})-(\d{2})-(\d{2})$/);
  if (!match) return "";
  return `${match[3]}/${match[2]}/${match[1]}`;
}

function isoFromDigits(digits: string): string | null {
  if (digits.length !== 8) return null;
  const day = digits.slice(0, 2);
  const month = digits.slice(2, 4);
  const year = digits.slice(4, 8);
  const iso = `${year}-${month}-${day}`;
  if (!isIsoDate(iso) || iso < "1900-01-01" || iso > todayIso()) return null;
  return iso;
}

function maskDob(raw: string): string {
  const digits = raw.replace(/\D/g, "").slice(0, 8);
  const parts = [digits.slice(0, 2), digits.slice(2, 4), digits.slice(4, 8)].filter(Boolean);
  return parts.join("/");
}

function viewFromIso(value: string): { year: number; month: number } {
  const match = value.match(/^(\d{4})-(\d{2})-/);
  if (match?.[1] && match[2]) return { year: Number(match[1]), month: Number(match[2]) };
  return { year: 1990, month: 1 };
}

export function BirthDateField({
  value,
  invalid,
  onChange,
}: {
  value: string;
  invalid: boolean;
  onChange: (iso: string) => void;
}) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [text, setText] = useState(displayFromIso(value));
  const [view, setView] = useState(() => viewFromIso(value));
  const yearNow = Number(todayIso().slice(0, 4));
  const years = Array.from({ length: yearNow - 1899 }, (_, index) => yearNow - index);

  useEffect(() => {
    if (!open) return;
    const close = (event: MouseEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const commitText = (next: string) => {
    setText(next);
    const iso = isoFromDigits(next.replace(/\D/g, ""));
    onChange(iso ?? "");
    if (iso) setView(viewFromIso(iso));
  };

  const pick = (day: number) => {
    const iso = `${view.year}-${String(view.month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
    if (iso > todayIso() || iso < "1900-01-01") return;
    onChange(iso);
    setText(displayFromIso(iso));
    setOpen(false);
  };

  const shiftMonth = (delta: number) => {
    const index = view.year * 12 + (view.month - 1) + delta;
    const year = Math.floor(index / 12);
    const month = (index % 12) + 1;
    if (year < 1900 || year > yearNow) return;
    setView({ year, month });
  };

  const firstWeekday = (new Date(Date.UTC(view.year, view.month - 1, 1)).getUTCDay() + 6) % 7;
  const count = daysInMonth(view.year, view.month);
  const cells: Array<number | null> = [
    ...Array.from({ length: firstWeekday }, () => null),
    ...Array.from({ length: count }, (_, index) => index + 1),
  ];
  const selectedDay = value.startsWith(`${view.year}-${String(view.month).padStart(2, "0")}-`)
    ? Number(value.slice(8, 10))
    : 0;

  return (
    <div ref={rootRef} className="relative">
      <div
        className={cn(
          "mt-1 flex h-9 items-center rounded-md border bg-surface-2 focus-within:border-brand",
          invalid ? "border-danger" : "border-line"
        )}
      >
        <input
          aria-label="Ngày sinh"
          inputMode="numeric"
          autoComplete="bday"
          placeholder="16/06/1981"
          className="h-full min-w-0 flex-1 bg-transparent px-2 text-sm text-text outline-none placeholder:text-text-dim"
          value={text}
          onChange={(event) => commitText(maskDob(event.target.value))}
          onFocus={() => setOpen(false)}
        />
        <button
          type="button"
          aria-label="Mở lịch"
          aria-expanded={open}
          className="mr-1 flex h-7 w-7 items-center justify-center rounded text-text-dim hover:bg-surface hover:text-text"
          onClick={() => {
            if (value) setView(viewFromIso(value));
            setOpen((current) => !current);
          }}
        >
          <Calendar className="h-4 w-4" />
        </button>
      </div>
      {open ? (
        <div className="absolute left-0 top-10 z-30 w-72 rounded-lg border border-line bg-surface p-3 shadow-lg">
          <div className="flex items-center gap-1">
            <button
              type="button"
              aria-label="Tháng trước"
              className="flex h-8 w-8 items-center justify-center rounded text-text-dim hover:bg-surface-2 hover:text-text"
              onClick={() => shiftMonth(-1)}
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <select
              aria-label="Tháng"
              className="h-8 min-w-0 flex-1 rounded-md border border-line bg-surface-2 px-2 text-sm text-text"
              value={view.month}
              onChange={(event) => setView((current) => ({ ...current, month: Number(event.target.value) }))}
            >
              {MONTHS.map((month, index) => (
                <option key={month} value={index + 1}>
                  {month}
                </option>
              ))}
            </select>
            <select
              aria-label="Năm"
              className="h-8 w-20 rounded-md border border-line bg-surface-2 px-1 text-sm text-text"
              value={view.year}
              onChange={(event) => setView((current) => ({ ...current, year: Number(event.target.value) }))}
            >
              {years.map((year) => (
                <option key={year} value={year}>
                  {year}
                </option>
              ))}
            </select>
            <button
              type="button"
              aria-label="Tháng sau"
              className="flex h-8 w-8 items-center justify-center rounded text-text-dim hover:bg-surface-2 hover:text-text"
              onClick={() => shiftMonth(1)}
            >
              <ChevronRight className="h-4 w-4" />
            </button>
          </div>
          <div className="mt-3 grid grid-cols-7 gap-1 text-center text-[11px] text-text-dim">
            {WEEKDAYS.map((day) => (
              <span key={day}>{day}</span>
            ))}
          </div>
          <div className="mt-1 grid grid-cols-7 gap-1">
            {cells.map((day, index) => {
              if (!day) return <span key={`empty-${index}`} />;
              const iso = `${view.year}-${String(view.month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
              const disabled = iso > todayIso();
              const selected = day === selectedDay;
              return (
                <button
                  key={iso}
                  type="button"
                  disabled={disabled}
                  className={cn(
                    "h-8 rounded text-sm",
                    selected ? "bg-brand text-[#101412]" : "text-text hover:bg-surface-2",
                    disabled && "cursor-not-allowed text-text-dim opacity-40 hover:bg-transparent"
                  )}
                  onClick={() => pick(day)}
                >
                  {day}
                </button>
              );
            })}
          </div>
        </div>
      ) : null}
    </div>
  );
}
