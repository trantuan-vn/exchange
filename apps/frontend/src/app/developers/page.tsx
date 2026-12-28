"use client";

import { useEffect, useMemo, useState } from "react";
import Link from "next/link";
import { Braces, ChevronDown, KeyRound } from "lucide-react";
import { getApiUrl } from "@/lib/api";
import { cn } from "@/lib/utils";
import { useUiStore } from "@/lib/ui-store";
import { PageFrame } from "@/components/shell/PageFrame";
import { LANGUAGES, codeSample, type LanguageId, type SampleKind } from "./samples";

type TocItem = { id: string; label: string };

type Guide = { id: string; label: string; sections: TocItem[] };

type LocaleCopy = {
  title: string;
  lead: string;
  guidesTitle: string;
  bot1: string;
  copy: string;
  copied: string;
  manage: string;
  toc: TocItem[];
  steps: string[];
  allowlistNote: string;
  sessionNote: string;
  signIntro: string;
  signNote: string;
  examples: string;
  order: string;
  wsHint: string;
  endpoints: string;
  errors: string;
  limits: string;
  socket: string;
  socketLink: string;
  money: string;
  cols: { method: string; path: string; scope: string; body: string; code: string; http: string; meaning: string };
  facts: { rest: string; ws: string; docs: string };
};

const vi: LocaleCopy = {
  title: "Tài liệu API",
  lead: "Tạo khóa trong Tài khoản, ký mỗi request bằng HMAC-SHA256, rồi gọi các đường đọc và đặt lệnh.",
  guidesTitle: "Hướng dẫn",
  bot1: "Bot 1",
  copy: "Chép",
  copied: "Đã chép",
  manage: "Mở trang API key",
  toc: [
    { id: "start", label: "Bắt đầu" },
    { id: "keys", label: "Tạo khóa" },
    { id: "sign", label: "Chữ ký" },
    { id: "examples", label: "Ví dụ" },
    { id: "endpoints", label: "Đường dẫn" },
    { id: "errors", label: "Mã lỗi" },
    { id: "limits", label: "Tốc độ" },
    { id: "ws", label: "WebSocket" },
  ],
  steps: [
    "Đăng nhập trên sàn.",
    "Mở Tài khoản và chọn thẻ API key.",
    "Đặt tên, rồi bật Đọc, Đặt lệnh, hoặc cả hai.",
    "Khóa đặt lệnh bắt buộc có danh sách IP dạng CIDR, mỗi dòng một dải.",
    "Tạo khóa và lưu secret ngay. Sàn không hiện lại.",
    "Thu hồi khóa trên cùng trang khi không còn dùng.",
  ],
  allowlistNote:
    "Ví dụ 203.0.113.10/32. Nếu API chạy trong Docker, request từ máy host thường được thấy là IP của bridge, chẳng hạn 172.20.0.1/32.",
  sessionNote: "Tạo, xem và thu hồi khóa dùng phiên đăng nhập trên web. Khóa API không gọi được những đường đó.",
  signIntro:
    "Ký đúng byte body sẽ gửi. Mỗi trường một dòng, không thêm dòng trống cuối. Khóa HMAC là 32 byte giải từ hex, không phải chuỗi hex.",
  signNote:
    "Cửa sổ nhận mặc định 5000 ms, tối đa 60000. Timestamp là Unix milli. path gồm query nếu có, không gồm host.",
  examples: "Chọn ngôn ngữ, điền key_id và secret, rồi chạy. Mẫu ký đúng byte body được gửi.",
  order:
    "price và size là chuỗi số nguyên. size là đơn vị nhỏ nhất của tài sản cơ sở. price là đơn vị nhỏ nhất của tài sản định giá cho một đơn vị cơ sở. BTC/VND có lot 10000. Mỗi lệnh mới dùng một command_id. Gửi lại cùng command_id và cùng body thì nhận lại đúng lệnh. Đổi body với cùng command_id thì nhận COMMAND_CONFLICT. Server gán source = api.",
  wsHint: "Gửi auth_api trước, rồi mới subscribe kênh riêng. Cần can_read. Cửa sổ cố định 5000 ms.",
  endpoints: "can_read cho đọc. can_trade cho đặt và hủy lệnh. Rút và chuyển luôn trả API_KEY_SCOPE.",
  errors: "MAC sai, khóa không tồn tại và khóa đã thu hồi dùng chung một mã, để không lộ khóa có tồn tại hay không.",
  limits: "Mỗi khóa, cửa sổ 10 giây: 200 request đọc và 100 request giao dịch. Vượt trần trả 429 kèm Retry-After.",
  socket:
    "Xâu ký là exchange.ws.v1, key_id và timestamp, mỗi trường một dòng. Chữ ký là HMAC-SHA256 hex của 32 byte secret.",
  socketLink: "Mẫu kết nối nằm ở Ví dụ, tab WebSocket.",
  money: "Rút và chuyển không xác thực bằng khóa API.",
  cols: {
    method: "Phương thức",
    path: "Đường dẫn",
    scope: "Quyền",
    body: "Body",
    code: "Mã",
    http: "HTTP",
    meaning: "Ý nghĩa",
  },
  facts: { rest: "REST", ws: "WebSocket", docs: "OpenAPI" },
};

const en: LocaleCopy = {
  title: "API reference",
  lead: "Create a key in Account, sign each request with HMAC-SHA256, then call the read and trade routes.",
  guidesTitle: "Guides",
  bot1: "Bot 1",
  copy: "Copy",
  copied: "Copied",
  manage: "Open API keys",
  toc: [
    { id: "start", label: "Start" },
    { id: "keys", label: "Create a key" },
    { id: "sign", label: "Signature" },
    { id: "examples", label: "Examples" },
    { id: "endpoints", label: "Routes" },
    { id: "errors", label: "Errors" },
    { id: "limits", label: "Limits" },
    { id: "ws", label: "WebSocket" },
  ],
  steps: [
    "Log in on the exchange.",
    "Open Account and select the API keys tab.",
    "Set a label, then turn on Read, Trade, or both.",
    "A trade key requires an IP allowlist, one CIDR per line.",
    "Create the key and save the secret immediately. It is not shown again.",
    "Revoke the key on the same page when you stop using it.",
  ],
  allowlistNote:
    "For example 203.0.113.10/32. If the API runs in Docker, a request from the host is usually seen as the bridge address, such as 172.20.0.1/32.",
  sessionNote:
    "Creating, listing, and revoking keys uses the logged-in web session. An API key cannot call those routes.",
  signIntro:
    "Sign the exact body bytes you send. One field per line, with no trailing blank line. The HMAC key is the 32 decoded bytes, not the hex text.",
  signNote:
    "The receive window defaults to 5000 ms and caps at 60000. The timestamp is Unix milliseconds. path includes the query string when present, and never the host.",
  examples: "Pick a language, fill in key_id and the secret, then run. The sample signs the exact body bytes it sends.",
  order:
    "price and size are integer strings. size is in the base asset's smallest unit. price is quote units for one whole base unit. BTC/VND has a lot of 10000. Each new order uses a new command_id. Sending the same command_id and the same body returns that order again. A different body with the same command_id returns COMMAND_CONFLICT. The server assigns source = api.",
  wsHint:
    "Send auth_api before subscribing to a private channel. It requires can_read. The window is fixed at 5000 ms.",
  endpoints:
    "can_read covers reads. can_trade covers placing and cancelling orders. Withdrawals and transfers return API_KEY_SCOPE.",
  errors:
    "A bad MAC, an unknown key, and a revoked key share one code, so a caller cannot tell whether the key exists.",
  limits:
    "Per key, in a 10 second window: 200 read requests and 100 trade requests. Over the cap the response is 429 with Retry-After.",
  socket:
    "The signed string is exchange.ws.v1, key_id, and timestamp, one field per line. The signature is hex HMAC-SHA256 of the 32-byte secret.",
  socketLink: "The connection sample is under Examples, on the WebSocket tab.",
  money: "Withdrawals and transfers cannot be authenticated with an API key.",
  cols: {
    method: "Method",
    path: "Path",
    scope: "Scope",
    body: "Body",
    code: "Code",
    http: "HTTP",
    meaning: "Meaning",
  },
  facts: { rest: "REST", ws: "WebSocket", docs: "OpenAPI" },
};

const ENDPOINTS = [
  ["POST", "/api/info", "can_read", '{"type":"all_markets"}'],
  ["POST", "/api/user", "can_read", '{"type":"balances"}'],
  ["POST", "/api/candles", "can_read", '{"market_id":"BTC/VND","interval":"1m","from":0,"to":0}'],
  ["POST", "/api/trade", "can_trade", '{"type":"place_order",...}'],
  ["POST", "/api/withdrawals", "—", "API_KEY_SCOPE"],
  ["POST", "/api/transfers", "—", "API_KEY_SCOPE"],
];

const ERRORS = [
  ["TIMESTAMP", "400", "Đồng hồ lệch quá cửa sổ nhận"],
  ["API_KEY_REVOKED", "401", "MAC sai, khóa lạ, hoặc đã thu hồi"],
  ["API_KEY_SCOPE", "403", "Thiếu quyền, hoặc gọi đường rút"],
  ["API_KEY_IP", "403", "IP không nằm trong danh sách"],
  ["FORBIDDEN", "403", "Phiên đăng nhập và khóa không cùng tài khoản"],
  ["RATE_LIMIT", "429", "Quá số request trong 10 giây"],
  ["COMMAND_CONFLICT", "409", "Cùng command_id, body khác"],
  ["INVALID_PARAMETER", "400", "Body hoặc tham số không hợp lệ"],
];

const ERRORS_EN = [
  ["TIMESTAMP", "400", "Clock skew is outside the receive window"],
  ["API_KEY_REVOKED", "401", "Bad MAC, unknown key, or revoked key"],
  ["API_KEY_SCOPE", "403", "Missing permission, or a withdrawal route"],
  ["API_KEY_IP", "403", "IP is outside the allowlist"],
  ["FORBIDDEN", "403", "The session and the key belong to different accounts"],
  ["RATE_LIMIT", "429", "Too many requests in 10 seconds"],
  ["COMMAND_CONFLICT", "409", "Same command_id with a different body"],
  ["INVALID_PARAMETER", "400", "Body or parameter is invalid"],
];

const HEADERS = [
  ["X-API-KEY", "key_id"],
  ["X-API-TIMESTAMP", "Unix ms"],
  ["X-API-RECV-WINDOW", "5000"],
  ["X-API-SIGN", "hex HMAC-SHA256"],
];

function anchor(guideId: string, sectionId: string) {
  return `${guideId}-${sectionId}`;
}

function useActiveSection(ids: string[]) {
  const key = ids.join("|");
  const [active, setActive] = useState(ids[0] ?? "");

  useEffect(() => {
    const idList = key.split("|").filter(Boolean);
    const nodes = idList.map((id) => document.getElementById(id)).filter((node): node is HTMLElement => node !== null);
    if (nodes.length === 0) return;
    const visible = new Set<string>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) visible.add(entry.target.id);
          else visible.delete(entry.target.id);
        }
        const next = idList.find((id) => visible.has(id));
        if (next) setActive(next);
      },
      { rootMargin: "-80px 0px -55% 0px", threshold: [0, 0.2] }
    );
    for (const node of nodes) observer.observe(node);
    return () => observer.disconnect();
  }, [key]);

  return active;
}

export default function DevelopersPage() {
  const locale = useUiStore((state) => state.locale);
  const copy = locale === "en" ? en : vi;
  const errors = locale === "en" ? ERRORS_EN : ERRORS;
  const base = getApiUrl();
  const ws = `${base.replace(/^http/, "ws")}/ws`;
  const guides = useMemo<Guide[]>(() => [{ id: "bot-1", label: copy.bot1, sections: copy.toc }], [copy]);
  const [guideId, setGuideId] = useState(guides[0]?.id ?? "");
  const [open, setOpen] = useState<Record<string, boolean>>({ "bot-1": true });
  const guide = guides.find((item) => item.id === guideId) ?? guides[0];
  const active = useActiveSection(guide ? guide.sections.map((item) => anchor(guide.id, item.id)) : []);
  const [sampleKind, setSampleKind] = useState<SampleKind>("rest");

  useEffect(() => {
    const hash = window.location.hash.slice(1);
    if (!hash) return;
    const match = guides.find((item) => item.sections.some((section) => anchor(item.id, section.id) === hash));
    if (!match) return;
    setGuideId(match.id);
    setOpen((current) => ({ ...current, [match.id]: true }));
  }, [guides]);

  function openSection(nextGuide: string, sectionId: string) {
    const id = anchor(nextGuide, sectionId);
    setGuideId(nextGuide);
    setOpen((current) => ({ ...current, [nextGuide]: true }));
    history.replaceState(null, "", `#${id}`);
    window.requestAnimationFrame(() => {
      document.getElementById(id)?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  }

  return (
    <PageFrame icon={<Braces />} title={copy.title} lead={copy.lead}>
      <div className="grid items-start gap-6 md:grid-cols-[15rem_minmax(0,1fr)] md:gap-10">
        <GuideTree
          label={copy.guidesTitle}
          guides={guides}
          open={open}
          activeGuide={guide?.id ?? ""}
          activeSection={active}
          onToggle={(id) => setOpen((current) => ({ ...current, [id]: !current[id] }))}
          onSelect={openSection}
        />

        {guide?.id === "bot-1" && (
          <div className="min-w-0">
            <Section id={anchor("bot-1", "start")} title={copy.toc[0]?.label ?? ""}>
              <div className="grid gap-2 sm:grid-cols-3">
                <Fact label={copy.facts.rest} value={base} />
                <Fact label={copy.facts.ws} value={ws} />
                <Fact label={copy.facts.docs} value={`${base}/api/docs`} href={`${base}/api/docs`} />
              </div>
            </Section>

            <Section id={anchor("bot-1", "keys")} title={copy.toc[1]?.label ?? ""}>
              <div className="rounded-lg border border-line bg-surface p-4">
                <ol className="space-y-2.5">
                  {copy.steps.map((step, index) => (
                    <li key={step} className="flex gap-3 text-sm leading-6">
                      <span className="mt-0.5 flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-brand/15 text-[11px] text-text">
                        {index + 1}
                      </span>
                      <span>{step}</span>
                    </li>
                  ))}
                </ol>
                <Link
                  href="/account#api-keys"
                  className="mt-4 inline-flex h-9 items-center gap-1.5 rounded-md bg-brand px-3 text-sm font-medium text-primary-foreground"
                >
                  <KeyRound className="h-3.5 w-3.5" />
                  {copy.manage}
                </Link>
              </div>
              <p className="text-sm leading-6 text-text-dim">{copy.allowlistNote}</p>
              <p className="text-sm leading-6 text-text-dim">{copy.sessionNote}</p>
            </Section>

            <Section id={anchor("bot-1", "sign")} title={copy.toc[2]?.label ?? ""}>
              <p>{copy.signIntro}</p>
              <Snippet
                label={copy.copy}
                done={copy.copied}
                code={`exchange.api.v1
{key_id}
{timestamp}
{recv_window}
POST
{path}
{sha256_hex(body)}`}
              />
              <div className="overflow-hidden rounded-lg border border-line">
                <table className="w-full text-left text-sm">
                  <tbody>
                    {HEADERS.map((row) => (
                      <tr key={row[0]} className="border-t border-line first:border-t-0">
                        <td className="px-3 py-2 font-mono text-xs text-text">{row[0]}</td>
                        <td className="px-3 py-2 text-text-dim">{row[1]}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <p className="text-text-dim">{copy.signNote}</p>
            </Section>

            <Section id={anchor("bot-1", "examples")} title={copy.toc[3]?.label ?? ""}>
              <p>{copy.examples}</p>
              <CodePanel
                base={base}
                ws={ws}
                kind={sampleKind}
                onKind={setSampleKind}
                copyLabel={copy.copy}
                copiedLabel={copy.copied}
                order={copy.order}
                wsHint={copy.wsHint}
              />
            </Section>

            <Section id={anchor("bot-1", "endpoints")} title={copy.toc[4]?.label ?? ""}>
              <p>{copy.endpoints}</p>
              <div className="overflow-x-auto rounded-lg border border-line">
                <table className="w-full text-left text-sm">
                  <thead className="bg-surface-2 text-xs text-text-dim">
                    <tr>
                      <th className="px-3 py-2 font-normal">{copy.cols.method}</th>
                      <th className="px-3 py-2 font-normal">{copy.cols.path}</th>
                      <th className="px-3 py-2 font-normal">{copy.cols.scope}</th>
                      <th className="px-3 py-2 font-normal">{copy.cols.body}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {ENDPOINTS.map((row) => (
                      <tr key={row[1]} className="border-t border-line">
                        <td className="px-3 py-2.5 font-mono text-xs">{row[0]}</td>
                        <td className="px-3 py-2.5 font-mono text-xs">{row[1]}</td>
                        <td className="px-3 py-2.5 font-mono text-xs text-text-dim">{row[2]}</td>
                        <td className="px-3 py-2.5 font-mono text-xs text-text-dim">{row[3]}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <p className="text-text-dim">{copy.money}</p>
            </Section>

            <Section id={anchor("bot-1", "errors")} title={copy.toc[5]?.label ?? ""}>
              <p>{copy.errors}</p>
              <div className="overflow-x-auto rounded-lg border border-line">
                <table className="w-full text-left text-sm">
                  <thead className="bg-surface-2 text-xs text-text-dim">
                    <tr>
                      <th className="px-3 py-2 font-normal">{copy.cols.code}</th>
                      <th className="px-3 py-2 font-normal">{copy.cols.http}</th>
                      <th className="px-3 py-2 font-normal">{copy.cols.meaning}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {errors.map((row) => (
                      <tr key={row[0]} className="border-t border-line">
                        <td className="px-3 py-2.5 font-mono text-xs whitespace-nowrap">{row[0]}</td>
                        <td className="px-3 py-2.5 font-mono text-xs text-text-dim">{row[1]}</td>
                        <td className="px-3 py-2.5 text-text">{row[2]}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </Section>

            <Section id={anchor("bot-1", "limits")} title={copy.toc[6]?.label ?? ""}>
              <p>{copy.limits}</p>
            </Section>

            <Section id={anchor("bot-1", "ws")} title={copy.toc[7]?.label ?? ""}>
              <p>{copy.socket}</p>
              <Snippet
                label={copy.copy}
                done={copy.copied}
                code={`exchange.ws.v1
{key_id}
{timestamp}`}
              />
              <p className="text-text-dim">
                <a
                  href={`#${anchor("bot-1", "examples")}`}
                  className="text-brand hover:underline"
                  onClick={(event) => {
                    event.preventDefault();
                    setSampleKind("ws");
                    openSection("bot-1", "examples");
                  }}
                >
                  {copy.socketLink}
                </a>
              </p>
              <p className="font-mono text-xs text-text-dim">{ws}</p>
            </Section>
          </div>
        )}
      </div>
    </PageFrame>
  );
}

function GuideTree({
  label,
  guides,
  open,
  activeGuide,
  activeSection,
  onToggle,
  onSelect,
}: {
  label: string;
  guides: Guide[];
  open: Record<string, boolean>;
  activeGuide: string;
  activeSection: string;
  onToggle: (id: string) => void;
  onSelect: (guideId: string, sectionId: string) => void;
}) {
  return (
    <nav aria-label={label} className="md:sticky md:top-16">
      <p className="px-2 pb-2 text-xs text-text-dim">{label}</p>
      <ul className="space-y-1">
        {guides.map((guide) => {
          const expanded = open[guide.id] ?? guide.id === activeGuide;
          return (
            <li key={guide.id}>
              <button
                type="button"
                className="flex w-full items-center gap-1.5 rounded-md px-2 py-1.5 text-left text-sm text-text hover:bg-surface-2"
                aria-expanded={expanded}
                onClick={() => onToggle(guide.id)}
              >
                <ChevronDown
                  className={cn(
                    "h-3.5 w-3.5 shrink-0 text-text-dim transition-transform duration-150",
                    !expanded && "-rotate-90"
                  )}
                />
                {guide.label}
              </button>
              {expanded && (
                <ul className="ml-4 border-l border-line py-0.5">
                  {guide.sections.map((section) => {
                    const id = anchor(guide.id, section.id);
                    const current = activeSection === id;
                    return (
                      <li key={section.id}>
                        <a
                          href={`#${id}`}
                          className={cn(
                            "block border-l-2 py-1.5 pl-3 text-sm",
                            current ? "border-brand text-text" : "border-transparent text-text-dim hover:text-text"
                          )}
                          aria-current={current ? "location" : undefined}
                          onClick={(event) => {
                            event.preventDefault();
                            onSelect(guide.id, section.id);
                          }}
                        >
                          {section.label}
                        </a>
                      </li>
                    );
                  })}
                </ul>
              )}
            </li>
          );
        })}
      </ul>
    </nav>
  );
}

function Section({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  return (
    <section id={id} className="mt-10 scroll-mt-16 space-y-3 text-sm leading-6 text-text first:mt-0">
      <h2 className="text-base text-text">{title}</h2>
      {children}
    </section>
  );
}

function Fact({ label, value, href }: { label: string; value: string; href?: string }) {
  const body = href ? (
    <a href={href} target="_blank" rel="noreferrer" className="text-brand hover:underline">
      {value}
    </a>
  ) : (
    value
  );
  return (
    <div className="rounded-lg border border-line bg-surface px-3 py-2.5">
      <p className="text-xs text-text-dim">{label}</p>
      <p className="mt-1 break-all font-mono text-xs text-text">{body}</p>
    </div>
  );
}

function CodePanel({
  base,
  ws,
  kind,
  onKind,
  copyLabel,
  copiedLabel,
  order,
  wsHint,
}: {
  base: string;
  ws: string;
  kind: SampleKind;
  onKind: (kind: SampleKind) => void;
  copyLabel: string;
  copiedLabel: string;
  order: string;
  wsHint: string;
}) {
  const [language, setLanguage] = useState<LanguageId>("python");
  const [copied, setCopied] = useState(false);
  const code = codeSample(language, kind, base, ws);

  return (
    <div className="overflow-hidden rounded-lg border border-line bg-surface">
      <div className="flex items-stretch border-b border-line">
        <div role="tablist" aria-label="Language" className="flex min-w-0 flex-1 overflow-x-auto">
          {LANGUAGES.map((item) => {
            const selected = language === item.id;
            return (
              <button
                key={item.id}
                type="button"
                role="tab"
                id={`lang-${item.id}`}
                aria-selected={selected}
                aria-controls="api-sample"
                className={cn(
                  "shrink-0 border-b-2 px-3 py-2 text-xs whitespace-nowrap",
                  selected ? "border-brand text-text" : "border-transparent text-text-dim hover:text-text"
                )}
                onClick={() => {
                  setLanguage(item.id);
                  setCopied(false);
                }}
              >
                {item.label}
              </button>
            );
          })}
        </div>
        <button
          type="button"
          className="shrink-0 border-l border-line px-3 text-xs text-text-dim hover:text-text"
          onClick={() => {
            void copyText(code).then((ok) => {
              if (!ok) return;
              setCopied(true);
              window.setTimeout(() => setCopied(false), 1200);
            });
          }}
        >
          {copied ? copiedLabel : copyLabel}
        </button>
      </div>
      <div className="flex gap-1 border-b border-line bg-surface-2 px-2 py-1.5" role="tablist" aria-label="Sample">
        {(
          [
            ["rest", "REST"],
            ["ws", "WebSocket"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={kind === id}
            className={cn(
              "rounded-md px-2.5 py-1 text-xs",
              kind === id ? "bg-surface text-text" : "text-text-dim hover:text-text"
            )}
            onClick={() => {
              onKind(id);
              setCopied(false);
            }}
          >
            {label}
          </button>
        ))}
      </div>
      <pre
        id="api-sample"
        role="tabpanel"
        aria-labelledby={`lang-${language}`}
        className="max-h-[28rem] overflow-auto bg-surface-2 p-4 font-mono text-xs leading-5 text-text"
      >
        {code}
      </pre>
      <p className="border-t border-line px-4 py-3 text-sm leading-6 text-text-dim">
        {kind === "rest" ? order : wsHint}
      </p>
    </div>
  );
}

function Snippet({ code, label, done }: { code: string; label: string; done: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="relative">
      <button
        type="button"
        className="absolute right-2 top-2 rounded border border-line bg-surface px-2 py-1 text-xs text-text-dim hover:text-text"
        onClick={() => {
          void copyText(code).then((ok) => {
            if (!ok) return;
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1200);
          });
        }}
      >
        {copied ? done : label}
      </button>
      <pre className="overflow-x-auto rounded-lg border border-line bg-surface-2 p-4 pr-16 font-mono text-xs leading-5 text-text">
        {code}
      </pre>
    </div>
  );
}

function copyText(code: string): Promise<boolean> {
  const fallback = () => {
    const area = document.createElement("textarea");
    area.value = code;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.left = "-9999px";
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand("copy");
    area.remove();
    return ok;
  };
  if (!navigator.clipboard?.writeText) return Promise.resolve(fallback());
  return navigator.clipboard.writeText(code).then(
    () => true,
    () => fallback()
  );
}
