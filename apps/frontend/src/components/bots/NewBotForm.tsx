"use client";

import { useEffect, useMemo, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useMarkets } from "@/lib/hooks/useMarkets";
import { useExchangeStore } from "@/lib/store";
import { atomsToDecimal, decimalToAtoms, formatAtoms } from "@/lib/money";
import {
  SessionApiError,
  botError,
  sessionJson,
  type BacktestRecord,
  type BacktestResult,
  type BacktestWindow,
  type BotDetail,
  type BotKind,
  type BotView,
  type DcaConfigBody,
  type GridConfigBody,
} from "@/lib/bots";
import { cn } from "@/lib/utils";

type Problem = { sentence: string; code?: string; detail?: string };

const inputClass = "mt-1 h-9 w-full rounded-md border border-line bg-surface-2 px-2 text-sm text-text";
const DAY = 24 * 60 * 60;

function toDateInput(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toISOString().slice(0, 10);
}

function fromDateInput(value: string): number | null {
  const time = Date.parse(`${value}T00:00:00Z`);
  return Number.isNaN(time) ? null : Math.floor(time / 1000);
}

export function NewBotForm() {
  const client = useExchangeClient();
  const router = useRouter();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const { markets, tokens, isLoading } = useMarkets();

  const [kind, setKind] = useState<BotKind>("grid");
  const [marketId, setMarketId] = useState("");
  const [lower, setLower] = useState("");
  const [upper, setUpper] = useState("");
  const [levels, setLevels] = useState("10");
  const [budget, setBudget] = useState("");
  const [spacing, setSpacing] = useState<GridConfigBody["spacing"]>("arithmetic");
  const [perSlice, setPerSlice] = useState("");
  const [intervalHours, setIntervalHours] = useState("24");
  const [total, setTotal] = useState("");
  const [ceiling, setCeiling] = useState("");

  const [draft, setDraft] = useState<BotView | null>(null);
  const [ack, setAck] = useState(false);
  const [busy, setBusy] = useState<"create" | "arm" | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);

  const tradable = useMemo(() => markets.filter((market) => market.status === "trading"), [markets]);
  const market = markets.find((item) => item.id === marketId);
  const quoteDecimals = tokens.find((token) => token.ticker === market?.quote_ticker)?.decimals ?? 0;
  const quoteTicker = market?.quote_ticker ?? "";

  useEffect(() => {
    const first = tradable[0];
    if (!marketId && first) setMarketId(first.id);
  }, [marketId, tradable]);

  useEffect(() => {
    if (!isAuthenticated) return;
    const id = new URLSearchParams(window.location.search).get("id");
    if (!id) return;
    let cancelled = false;
    void sessionJson<BotDetail>(`/api/bots/${encodeURIComponent(id)}`, client.rest.getSessionToken())
      .then(({ body }) => {
        if (cancelled) return;
        if (body.status !== "draft") {
          setProblem({ sentence: "Bot này không còn là bản nháp." });
          return;
        }
        setKind(body.kind as BotKind);
        setMarketId(body.market_id);
        setDraft(body);
      })
      .catch((error: unknown) => {
        if (!cancelled) setProblem(botError(error, "Không đọc được bản nháp."));
      });
    return () => {
      cancelled = true;
    };
  }, [client, isAuthenticated]);

  useEffect(() => {
    if (!draft || !market) return;
    const config = draft.config as Record<string, string | null>;
    if (draft.kind === "grid") {
      setLower(atomsToDecimal(config.lower_price ?? "0", quoteDecimals));
      setUpper(atomsToDecimal(config.upper_price ?? "0", quoteDecimals));
      setLevels(config.levels ?? "");
      setBudget(atomsToDecimal(config.quote_budget ?? "0", quoteDecimals));
      setSpacing((config.spacing as GridConfigBody["spacing"]) ?? "arithmetic");
    } else {
      setPerSlice(atomsToDecimal(config.quote_per_slice ?? "0", quoteDecimals));
      setIntervalHours(String(Number(config.interval_seconds ?? "3600") / 3600));
      setTotal(atomsToDecimal(config.max_quote_total ?? "0", quoteDecimals));
      setCeiling(config.ceiling_price ? atomsToDecimal(config.ceiling_price, quoteDecimals) : "");
    }
    // Fill the form once per loaded draft; later edits clear the draft instead.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft?.id, market?.id, quoteDecimals]);

  const edit = <T,>(setter: (value: T) => void) => (value: T) => {
    setter(value);
    setDraft(null);
    setAck(false);
    setProblem(null);
  };

  const config = (): GridConfigBody | DcaConfigBody | null => {
    if (kind === "grid") {
      const lowerAtoms = decimalToAtoms(lower, quoteDecimals);
      const upperAtoms = decimalToAtoms(upper, quoteDecimals);
      const budgetAtoms = decimalToAtoms(budget, quoteDecimals);
      if (!lowerAtoms || !upperAtoms || !budgetAtoms || !/^\d+$/.test(levels.trim())) return null;
      return {
        lower_price: lowerAtoms,
        upper_price: upperAtoms,
        levels: levels.trim(),
        quote_budget: budgetAtoms,
        spacing,
      };
    }
    const sliceAtoms = decimalToAtoms(perSlice, quoteDecimals);
    const totalAtoms = decimalToAtoms(total, quoteDecimals);
    const hours = Number(intervalHours);
    if (!sliceAtoms || !totalAtoms || !Number.isInteger(hours) || hours < 1) return null;
    let ceilingAtoms: string | null = null;
    if (ceiling.trim()) {
      ceilingAtoms = decimalToAtoms(ceiling, quoteDecimals);
      if (!ceilingAtoms) return null;
    }
    return {
      quote_per_slice: sliceAtoms,
      interval_seconds: String(hours * 3600),
      max_quote_total: totalAtoms,
      ceiling_price: ceilingAtoms,
    };
  };

  if (!isAuthenticated) {
    return <p className="rounded-lg border border-line bg-surface px-5 py-8 text-sm text-text">Đăng nhập để tạo bot.</p>;
  }

  const createDraft = async () => {
    const body = config();
    if (!market || !body) {
      setProblem({ sentence: "Điền đủ các ô bằng số dương." });
      return;
    }
    setBusy("create");
    setProblem(null);
    setAck(false);
    try {
      const next = await sessionJson<BotView>("/api/bots", client.rest.getSessionToken(), {
        method: "POST",
        body: JSON.stringify({ kind, market_id: market.id, config: body }),
      });
      setDraft(next.body);
      window.history.replaceState(null, "", `/bots/new?id=${encodeURIComponent(next.body.id)}`);
    } catch (error) {
      setProblem(botError(error, "Không tạo được bản nháp."));
    } finally {
      setBusy(null);
    }
  };

  const arm = async () => {
    if (!draft?.max_quote_locked || !ack) return;
    setBusy("arm");
    setProblem(null);
    try {
      await sessionJson<BotDetail>(`/api/bots/${encodeURIComponent(draft.id)}/arm`, client.rest.getSessionToken(), {
        method: "POST",
        body: JSON.stringify({ risk_ack: true, max_quote_locked: draft.max_quote_locked }),
      });
      router.push("/bots");
    } catch (error) {
      setProblem(botError(error, "Không bật được bot."));
    } finally {
      setBusy(null);
    }
  };

  const locked = draft?.max_quote_locked ?? null;

  return (
    <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(22rem,0.9fr)]">
      <div className="space-y-4">
        <form
          className="space-y-4 rounded-lg border border-line bg-surface p-4 md:p-5"
          onSubmit={(event) => {
            event.preventDefault();
            void createDraft();
          }}
        >
          <div className="inline-flex rounded-md border border-line p-0.5" role="tablist">
            {(["grid", "dca"] as const).map((item) => (
              <button
                key={item}
                type="button"
                role="tab"
                aria-selected={kind === item}
                className={cn(
                  "rounded px-3 py-1.5 text-sm",
                  kind === item ? "bg-surface-2 text-text" : "text-text-dim hover:text-text"
                )}
                onClick={() => edit(setKind)(item)}
              >
                {item === "grid" ? "Lưới (grid)" : "Mua định kỳ (DCA)"}
              </button>
            ))}
          </div>

          <label className="block text-xs text-text-dim">
            Thị trường
            <select
              className={inputClass}
              value={marketId}
              disabled={isLoading}
              onChange={(event) => edit(setMarketId)(event.target.value)}
            >
              {tradable.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.id}
                </option>
              ))}
            </select>
          </label>

          {kind === "grid" ? (
            <div className="grid gap-4 sm:grid-cols-2">
              <NumberField label={`Giá dưới (${quoteTicker})`} value={lower} onChange={edit(setLower)} />
              <NumberField label={`Giá trên (${quoteTicker})`} value={upper} onChange={edit(setUpper)} />
              <NumberField label="Số mức (2–100)" value={levels} onChange={edit(setLevels)} integer />
              <NumberField label={`Ngân sách (${quoteTicker})`} value={budget} onChange={edit(setBudget)} />
              <label className="block text-xs text-text-dim">
                Khoảng cách mức
                <select
                  className={inputClass}
                  value={spacing}
                  onChange={(event) => edit(setSpacing)(event.target.value as GridConfigBody["spacing"])}
                >
                  <option value="arithmetic">Đều theo giá</option>
                  <option value="geometric">Đều theo tỷ lệ</option>
                </select>
              </label>
              <p className="self-end text-xs text-text-dim sm:col-span-2">
                Giá phải khớp bước giá{market ? ` ${formatAtoms(market.tick_size, quoteDecimals)}` : ""}. Bot chỉ bán số{" "}
                {market?.base_ticker ?? "cơ sở"} mà chính nó đã mua.
              </p>
            </div>
          ) : (
            <div className="grid gap-4 sm:grid-cols-2">
              <NumberField label={`Mỗi lát (${quoteTicker})`} value={perSlice} onChange={edit(setPerSlice)} />
              <NumberField label="Mỗi lát cách nhau (giờ, tối thiểu 1)" value={intervalHours} onChange={edit(setIntervalHours)} integer />
              <NumberField label={`Tổng tối đa (${quoteTicker})`} value={total} onChange={edit(setTotal)} />
              <NumberField
                label={`Giá mua tối đa (${quoteTicker}, để trống nếu không đặt)`}
                value={ceiling}
                onChange={edit(setCeiling)}
              />
              <p className="text-xs text-text-dim sm:col-span-2">
                Tổng tối đa phải là bội của mỗi lát. Mỗi lát là lệnh limit; sau 60 giây chưa khớp hết thì phần còn lại bị hủy.
              </p>
            </div>
          )}

          {problem && !draft && <ProblemLine problem={problem} />}
          <button
            type="submit"
            disabled={busy !== null || !market}
            className="inline-flex h-9 items-center rounded-md bg-surface-2 px-3 text-sm text-text disabled:opacity-50"
          >
            {busy === "create" ? "Đang tính" : "Tạo bản nháp"}
          </button>
        </form>

        {draft && locked && (
          <section className="space-y-3 rounded-lg border border-brand/40 bg-surface p-4 md:p-5">
            <h2 className="text-sm text-text-dim">Xác nhận vốn khóa</h2>
            <p className="text-2xl font-medium text-text">
              <span className="num">{formatAtoms(locked, quoteDecimals)}</span>{" "}
              <span className="text-base text-text-dim">{quoteTicker}</span>
            </p>
            <label className="flex items-start gap-2 text-sm text-text">
              <input
                type="checkbox"
                className="mt-1"
                checked={ack}
                onChange={(event) => setAck(event.target.checked)}
              />
              <span>
                Tôi hiểu bot có thể khóa tới{" "}
                <strong className="num">
                  {formatAtoms(locked, quoteDecimals)} {quoteTicker}
                </strong>
                .{" "}
                {draft.kind === "grid"
                  ? "Giá ra ngoài vùng thì lưới không khớp thêm."
                  : "Giá vượt giá mua tối đa thì lát đặt tại giá đó và có thể không khớp."}{" "}
                Phí tính theo biểu đang niêm yết.
              </span>
            </label>
            {problem && <ProblemLine problem={problem} />}
            <div className="flex flex-wrap items-center gap-3">
              <button
                type="button"
                disabled={!ack || busy !== null}
                className="inline-flex h-9 items-center rounded-md bg-brand px-3 text-sm font-medium text-primary-foreground disabled:opacity-50"
                onClick={() => void arm()}
              >
                {busy === "arm" ? "Đang bật" : "Bật bot"}
              </button>
              <Link href="/bots" className="text-sm text-text-dim hover:text-text">
                Để nháp, quay lại danh sách
              </Link>
            </div>
          </section>
        )}
      </div>

      <BacktestPanel
        kind={kind}
        marketId={market?.id ?? null}
        quoteDecimals={quoteDecimals}
        quoteTicker={quoteTicker}
        config={config}
      />
    </div>
  );
}

function NumberField({
  label,
  value,
  onChange,
  integer = false,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  integer?: boolean;
}) {
  return (
    <label className="block text-xs text-text-dim">
      {label}
      <input
        inputMode={integer ? "numeric" : "decimal"}
        className={cn(inputClass, "num text-left")}
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </label>
  );
}

function ProblemLine({ problem }: { problem: Problem }) {
  return (
    <div className="text-sm text-down">
      <p>
        {problem.sentence} {problem.code && <span className="text-text-dim">{problem.code}</span>}
      </p>
      {problem.detail && <p className="mt-0.5 font-mono text-xs text-text-dim">{problem.detail}</p>}
    </div>
  );
}

function BacktestPanel({
  kind,
  marketId,
  quoteDecimals,
  quoteTicker,
  config,
}: {
  kind: BotKind;
  marketId: string | null;
  quoteDecimals: number;
  quoteTicker: string;
  config: () => GridConfigBody | DcaConfigBody | null;
}) {
  const client = useExchangeClient();
  const [now] = useState(() => Math.floor(Date.now() / 1000 / DAY) * DAY);
  const [from, setFrom] = useState(() => toDateInput(now - 30 * DAY));
  const [oosFrom, setOosFrom] = useState(() => toDateInput(now - 10 * DAY));
  const [to, setTo] = useState(() => toDateInput(now));
  const [slippage, setSlippage] = useState("10");
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<BacktestResult | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);

  const run = async () => {
    const body = config();
    const start = fromDateInput(from);
    const split = fromDateInput(oosFrom);
    const end = fromDateInput(to);
    if (!marketId || !body) {
      setProblem({ sentence: "Điền cấu hình bên trái trước khi chạy thử." });
      return;
    }
    if (start === null || split === null || end === null || !(start < split && split < end)) {
      setProblem({ sentence: "Ngày phải theo thứ tự: bắt đầu, mốc ngoài mẫu, kết thúc." });
      return;
    }
    const bps = Number(slippage);
    setRunning(true);
    setProblem(null);
    setResult(null);
    try {
      const token = client.rest.getSessionToken();
      const submitted = await sessionJson<BacktestResult | { id: string }>("/api/bots/backtests", token, {
        method: "POST",
        body: JSON.stringify({
          kind,
          market_id: marketId,
          config: body,
          from: start,
          oos_from: split,
          to: end,
          slippage_bps: Number.isInteger(bps) && bps >= 0 ? bps : 10,
        }),
      });
      if (submitted.status === 202 && "id" in submitted.body) {
        setResult(await poll(submitted.body.id, token));
      } else {
        setResult(submitted.body as BacktestResult);
      }
    } catch (error) {
      setProblem(botError(error, "Không chạy được backtest."));
    } finally {
      setRunning(false);
    }
  };

  const poll = async (id: string, token: string | null): Promise<BacktestResult> => {
    for (;;) {
      await new Promise((resolve) => window.setTimeout(resolve, 2000));
      const record = await sessionJson<BacktestRecord>(`/api/bots/backtests/${encodeURIComponent(id)}`, token);
      if (record.body.status === "done" && record.body.result) return record.body.result;
      if (record.body.status === "failed") {
        throw new SessionApiError("backtest failed", record.body.error_code ?? undefined, 200);
      }
    }
  };

  return (
    <section className="space-y-4 rounded-lg border border-line bg-surface p-4 md:p-5">
      <div>
        <h2 className="text-sm text-text-dim">Backtest</h2>
        <p className="mt-1 text-xs text-text-dim">
          Chạy thử cấu hình bên trái trên nến đã lưu ({kind === "grid" ? "nến 1 phút" : "nến 1 giờ"}). Không tạo bot, không đặt
          lệnh.
        </p>
      </div>
      <div className="grid gap-3 sm:grid-cols-2">
        <label className="block text-xs text-text-dim">
          Bắt đầu
          <input type="date" className={inputClass} value={from} onChange={(event) => setFrom(event.target.value)} />
        </label>
        <label className="block text-xs text-text-dim">
          Mốc ngoài mẫu
          <input type="date" className={inputClass} value={oosFrom} onChange={(event) => setOosFrom(event.target.value)} />
        </label>
        <label className="block text-xs text-text-dim">
          Kết thúc
          <input type="date" className={inputClass} value={to} onChange={(event) => setTo(event.target.value)} />
        </label>
        <label className="block text-xs text-text-dim">
          Trượt giá (bps, 10–100)
          <input
            inputMode="numeric"
            className={cn(inputClass, "num text-left")}
            value={slippage}
            onChange={(event) => setSlippage(event.target.value)}
          />
        </label>
      </div>
      {problem && <ProblemLine problem={problem} />}
      <button
        type="button"
        disabled={running || !marketId}
        className="inline-flex h-9 items-center rounded-md bg-surface-2 px-3 text-sm text-text disabled:opacity-50"
        onClick={() => void run()}
      >
        {running ? "Đang chạy" : "Chạy backtest"}
      </button>

      {result && (
        <div className="space-y-3">
          <div className="grid gap-3 sm:grid-cols-2">
            <WindowColumn title="Trong mẫu" window={result.in_sample} decimals={quoteDecimals} ticker={quoteTicker} />
            <WindowColumn title="Ngoài mẫu" window={result.out_of_sample} decimals={quoteDecimals} ticker={quoteTicker} />
          </div>
          <p className="rounded-md border border-line bg-surface-2 px-3 py-2 text-xs text-text">{result.disclaimer}</p>
        </div>
      )}
    </section>
  );
}

function WindowColumn({
  title,
  window,
  decimals,
  ticker,
}: {
  title: string;
  window: BacktestWindow;
  decimals: number;
  ticker: string;
}) {
  const rows: [string, string][] = [
    ["Số lần khớp", window.trade_count],
    ["Phí", `${formatAtoms(window.fees_quote, decimals)} ${ticker}`],
    ["Kết quả ròng", `${formatAtoms(window.net_quote, decimals)} ${ticker}`],
    ["Sụt giảm lớn nhất", `${formatAtoms(window.max_drawdown_quote, decimals)} ${ticker}`],
  ];
  return (
    <div className="rounded-md border border-line p-3">
      <h3 className="text-xs text-text-dim">{title}</h3>
      <dl className="mt-2 space-y-1.5 text-sm">
        {rows.map(([label, value]) => (
          <div key={label} className="flex justify-between gap-3">
            <dt className="text-text-dim">{label}</dt>
            <dd className="num text-right text-text">{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
