"use client";

import { useState } from "react";
import { Braces } from "lucide-react";
import { getApiUrl } from "@/lib/api";
import { useUiStore } from "@/lib/ui-store";

const PYTHON = `import hashlib, hmac, json, time, urllib.request

BASE = "http://localhost:8888"
KEY_ID = "exk_..."
SECRET = bytes.fromhex("...")  # 32 bytes decoded from the hex secret

def request(path, body):
    raw = json.dumps(body, separators=(",", ":")).encode()
    timestamp = str(int(time.time() * 1000))
    window = "5000"
    message = "\\n".join([
        "exchange.api.v1",
        KEY_ID,
        timestamp,
        window,
        "POST",
        path,
        hashlib.sha256(raw).hexdigest(),
    ])
    signature = hmac.new(SECRET, message.encode(), hashlib.sha256).hexdigest()
    call = urllib.request.Request(
        BASE + path,
        data=raw,
        method="POST",
        headers={
            "Content-Type": "application/json",
            "X-API-KEY": KEY_ID,
            "X-API-TIMESTAMP": timestamp,
            "X-API-RECV-WINDOW": window,
            "X-API-SIGN": signature,
        },
    )
    with urllib.request.urlopen(call) as response:
        return json.load(response)

print(request("/api/info", {"type": "all_markets"}))
print(request("/api/user", {"type": "balances"}))
`;

const NODE = `import { createHash, createHmac } from "node:crypto";

const base = "http://localhost:8888";
const keyId = "exk_...";
const secret = Buffer.from("...", "hex"); // 32 bytes, not the hex text

async function request(path, body) {
  const raw = Buffer.from(JSON.stringify(body));
  const timestamp = Date.now().toString();
  const window = "5000";
  const message = [
    "exchange.api.v1",
    keyId,
    timestamp,
    window,
    "POST",
    path,
    createHash("sha256").update(raw).digest("hex"),
  ].join("\\n");
  const signature = createHmac("sha256", secret).update(message).digest("hex");
  const response = await fetch(base + path, {
    method: "POST",
    body: raw,
    headers: {
      "content-type": "application/json",
      "X-API-KEY": keyId,
      "X-API-TIMESTAMP": timestamp,
      "X-API-RECV-WINDOW": window,
      "X-API-SIGN": signature,
    },
  });
  return response.json();
}

console.log(await request("/api/info", { type: "all_markets" }));
console.log(await request("/api/user", { type: "balances" }));
`;

const SHELL = `KEY_ID=exk_...
SECRET_HEX=...
BODY='{"type":"all_markets"}'
TS=$(($(date +%s) * 1000))
WINDOW=5000
PATH_Q=/api/info
HASH=$(printf '%s' "$BODY" | openssl dgst -sha256 | awk '{print $NF}')
MSG=$(printf 'exchange.api.v1\\n%s\\n%s\\n%s\\nPOST\\n%s\\n%s' "$KEY_ID" "$TS" "$WINDOW" "$PATH_Q" "$HASH")
SIGN=$(printf '%s' "$MSG" | openssl dgst -sha256 -mac HMAC -macopt hexkey:"$SECRET_HEX" | awk '{print $NF}')
curl -s "http://localhost:8888$PATH_Q" \\
  -H 'content-type: application/json' \\
  -H "X-API-KEY: $KEY_ID" \\
  -H "X-API-TIMESTAMP: $TS" \\
  -H "X-API-RECV-WINDOW: $WINDOW" \\
  -H "X-API-SIGN: $SIGN" \\
  -d "$BODY"
`;

const ORDER = `import uuid
print(request("/api/trade", {
    "type": "place_order",
    "command_id": str(uuid.uuid4()),
    "market_id": "BTC/VND",
    "side": "buy",
    "order_type": "limit",
    "price": "2500000000",
    "size": "10000",
}))
`;

const WS = `{"type":"auth_api","key_id":"exk_...","timestamp":1730000000000,"signature":"..."}`;

type LocaleCopy = {
  title: string;
  lead: string;
  copy: string;
  copied: string;
  toc: { id: string; label: string }[];
  create: string;
  signIntro: string;
  signNote: string;
  examples: string;
  order: string;
  endpoints: string;
  errors: string;
  limits: string;
  socket: string;
  money: string;
};

const vi: LocaleCopy = {
  title: "Tài liệu API",
  lead: "Tạo khóa trong phiên đăng nhập, ký mỗi request bằng HMAC-SHA256, rồi gọi các đường đọc và đặt lệnh. Bí mật chỉ trả về một lần lúc tạo.",
  copy: "Chép",
  copied: "Đã chép",
  toc: [
    { id: "start", label: "Bắt đầu" },
    { id: "keys", label: "Tạo khóa" },
    { id: "sign", label: "Chữ ký" },
    { id: "examples", label: "Ví dụ" },
    { id: "order", label: "Đặt lệnh" },
    { id: "endpoints", label: "Đường dẫn" },
    { id: "errors", label: "Mã lỗi" },
    { id: "limits", label: "Tốc độ" },
    { id: "ws", label: "WebSocket" },
  ],
  create:
    "Đăng nhập trên sàn, lấy token trong sessionStorage khóa exchange.session, rồi tạo khóa bằng Bearer. Khóa API không gọi được các đường này. Khóa giao dịch bắt buộc có dải IP. Trên máy này API chạy trong Docker, nên request từ máy chủ tới localhost được nhìn thấy là 172.20.0.1.",
  signIntro:
    "Ký đúng byte body sẽ gửi. Mỗi trường một dòng, không thêm dòng trống cuối. Khóa HMAC là 32 byte giải từ hex, không phải chuỗi hex.",
  signNote: "Cửa sổ nhận mặc định 5000 ms, tối đa 60000. Timestamp là Unix milli.",
  examples: "Điền key_id và secret vào mẫu rồi chạy. Mẫu Python và Node tự lấy timestamp.",
  order:
    "price và size là chuỗi số nguyên. size tính bằng đơn vị nhỏ nhất của tài sản cơ sở. price là đơn vị nhỏ nhất của tài sản định giá cho một đơn vị cơ sở. BTC/VND có lot 10000. Gửi lại cùng command_id và cùng body thì nhận lại đúng lệnh đó. Đổi body với cùng command_id thì nhận COMMAND_CONFLICT. Server gán source = api.",
  endpoints: "can_read cho đọc. can_trade cho đặt và hủy lệnh. Rút và chuyển luôn trả API_KEY_SCOPE.",
  errors: "MAC sai, khóa không tồn tại và khóa đã thu hồi dùng chung một mã, để không lộ khóa có tồn tại hay không.",
  limits: "Mỗi khóa, cửa sổ 10 giây: 200 request đọc và 100 request giao dịch. Vượt trần trả 429 kèm Retry-After.",
  socket: "Gửi auth_api trước khi vào kênh riêng. Cần can_read. Cửa sổ cố định 5000 ms. Xâu ký là exchange.ws.v1, key_id, timestamp, mỗi trường một dòng.",
  money: "Rút và chuyển không dùng được bằng khóa API.",
};

const en: LocaleCopy = {
  title: "API reference",
  lead: "Create a key from a logged-in session, sign each request with HMAC-SHA256, then call the read and trade routes. The secret is returned once, at creation.",
  copy: "Copy",
  copied: "Copied",
  toc: [
    { id: "start", label: "Start" },
    { id: "keys", label: "Create a key" },
    { id: "sign", label: "Signature" },
    { id: "examples", label: "Examples" },
    { id: "order", label: "Place an order" },
    { id: "endpoints", label: "Routes" },
    { id: "errors", label: "Errors" },
    { id: "limits", label: "Limits" },
    { id: "ws", label: "WebSocket" },
  ],
  create:
    "Log in, read the token from sessionStorage key exchange.session, then create the key with that Bearer token. An API key cannot call these routes. A trade key requires an IP allowlist. On this machine the API runs in Docker, so a request from the host to localhost is seen as 172.20.0.1.",
  signIntro:
    "Sign the exact body bytes you send. One field per line, with no trailing blank line. The HMAC key is the 32 decoded bytes, not the hex text.",
  signNote: "The receive window defaults to 5000 ms and caps at 60000. The timestamp is Unix milliseconds.",
  examples: "Fill in key_id and the secret, then run. The Python and Node samples take the timestamp themselves.",
  order:
    "price and size are integer strings. size is in the base asset's smallest unit. price is quote units for one whole base unit. BTC/VND has a lot of 10000. Sending the same command_id and the same body returns that order again. A different body with the same command_id returns COMMAND_CONFLICT. The server assigns source = api.",
  endpoints: "can_read covers reads. can_trade covers placing and cancelling orders. Withdrawals and transfers return API_KEY_SCOPE.",
  errors: "A bad MAC, an unknown key, and a revoked key share one code, so a caller cannot tell whether the key exists.",
  limits: "Per key, in a 10 second window: 200 read requests and 100 trade requests. Over the cap the response is 429 with Retry-After.",
  socket:
    "Send auth_api before a private channel. It requires can_read. The window is fixed at 5000 ms. The signed string is exchange.ws.v1, key_id, and timestamp, one field per line.",
  money: "Withdrawals and transfers cannot be authenticated with an API key.",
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
  ["FORBIDDEN", "403", "Bearer và khóa không cùng tài khoản"],
  ["RATE_LIMIT", "429", "Quá số request trong 10 giây"],
  ["COMMAND_CONFLICT", "409", "Cùng command_id, body khác"],
  ["INVALID_PARAMETER", "400", "Body hoặc tham số không hợp lệ"],
];

const ERRORS_EN = [
  ["TIMESTAMP", "400", "Clock skew is outside the receive window"],
  ["API_KEY_REVOKED", "401", "Bad MAC, unknown key, or revoked key"],
  ["API_KEY_SCOPE", "403", "Missing permission, or a withdrawal route"],
  ["API_KEY_IP", "403", "IP is outside the allowlist"],
  ["FORBIDDEN", "403", "Bearer session and key belong to different accounts"],
  ["RATE_LIMIT", "429", "Too many requests in 10 seconds"],
  ["COMMAND_CONFLICT", "409", "Same command_id with a different body"],
  ["INVALID_PARAMETER", "400", "Body or parameter is invalid"],
];

function withBase(source: string, base: string) {
  return source.replaceAll("http://localhost:8888", base);
}

export default function DevelopersPage() {
  const locale = useUiStore((state) => state.locale);
  const copy = locale === "en" ? en : vi;
  const errors = locale === "en" ? ERRORS_EN : ERRORS;
  const base = getApiUrl();
  const ws = `${base.replace(/^http/, "ws")}/ws`;
  const heading = (index: number) => copy.toc[index]?.label ?? "";

  return (
    <main className="mx-auto max-w-3xl px-4 py-8 pb-[calc(56px+env(safe-area-inset-bottom))] md:pb-10">
      <h1 className="inline-flex items-center gap-2 text-xl text-text">
        <Braces className="h-5 w-5 text-brand" />
        {copy.title}
      </h1>
      <p className="mt-3 text-sm leading-6 text-text-dim">{copy.lead}</p>
      <nav className="mt-4 flex flex-wrap gap-x-4 gap-y-1 text-sm">
        {copy.toc.map((item) => (
          <a key={item.id} href={`#${item.id}`} className="text-brand hover:underline">
            {item.label}
          </a>
        ))}
      </nav>

      <Section id="start" title={heading(0)}>
        <p>
          REST <Code>{base}</Code>
        </p>
        <p>
          WebSocket <Code>{ws}</Code>
        </p>
        <p>
          OpenAPI <Code>{base}/api/docs</Code>
        </p>
      </Section>

      <Section id="keys" title={heading(1)}>
        <p>{copy.create}</p>
        <Snippet
          label={copy.copy}
          done={copy.copied}
          code={`curl -s ${base}/api/keys \\
  -H "Authorization: Bearer $TOKEN" \\
  -H 'content-type: application/json' \\
  -d '{"label":"bot","can_read":true,"can_trade":true,"ip_allowlist":["172.20.0.1/32"]}'`}
        />
        <p className="text-text-dim">
          GET {base}/api/keys · POST {base}/api/keys/{"{id}"}/revoke
        </p>
      </Section>

      <Section id="sign" title={heading(2)}>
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
        <table className="mt-3 w-full text-left text-sm">
          <tbody>
            {[
              ["X-API-KEY", "key_id"],
              ["X-API-TIMESTAMP", "Unix ms"],
              ["X-API-RECV-WINDOW", "5000"],
              ["X-API-SIGN", "hex HMAC-SHA256"],
            ].map((row) => (
              <tr key={row[0]} className="border-t border-line">
                <td className="py-2 pr-4 font-mono text-xs text-text">{row[0]}</td>
                <td className="py-2 text-text-dim">{row[1]}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <p className="text-text-dim">{copy.signNote}</p>
      </Section>

      <Section id="examples" title={heading(3)}>
        <p>{copy.examples}</p>
        <h3 className="mt-4 text-sm text-text">Python</h3>
        <Snippet label={copy.copy} done={copy.copied} code={withBase(PYTHON, base)} />
        <h3 className="mt-4 text-sm text-text">Node.js</h3>
        <Snippet label={copy.copy} done={copy.copied} code={withBase(NODE, base)} />
        <h3 className="mt-4 text-sm text-text">curl</h3>
        <Snippet label={copy.copy} done={copy.copied} code={withBase(SHELL, base)} />
      </Section>

      <Section id="order" title={heading(4)}>
        <p>{copy.order}</p>
        <Snippet label={copy.copy} done={copy.copied} code={ORDER} />
      </Section>

      <Section id="endpoints" title={heading(5)}>
        <p>{copy.endpoints}</p>
        <Grid rows={ENDPOINTS} />
        <p className="text-text-dim">{copy.money}</p>
      </Section>

      <Section id="errors" title={heading(6)}>
        <p>{copy.errors}</p>
        <Grid rows={errors} />
      </Section>

      <Section id="limits" title={heading(7)}>
        <p>{copy.limits}</p>
      </Section>

      <Section id="ws" title={heading(8)}>
        <p>{copy.socket}</p>
        <Snippet
          label={copy.copy}
          done={copy.copied}
          code={`exchange.ws.v1
{key_id}
{timestamp}`}
        />
        <Snippet label={copy.copy} done={copy.copied} code={WS} />
        <p className="text-text-dim">{ws}</p>
      </Section>
    </main>
  );
}

function Section({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  return (
    <section id={id} className="mt-8 scroll-mt-20 space-y-3 text-sm leading-6 text-text">
      <h2 className="text-base text-text">{title}</h2>
      {children}
    </section>
  );
}

function Code({ children }: { children: React.ReactNode }) {
  return <span className="font-mono text-xs text-text">{children}</span>;
}

function Snippet({ code, label, done }: { code: string; label: string; done: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="relative">
      <button
        type="button"
        className="absolute right-2 top-2 rounded border border-line bg-surface px-2 py-1 text-xs text-text-dim hover:text-text"
        onClick={() => {
          const mark = () => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1200);
          };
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
            if (ok) mark();
          };
          if (!navigator.clipboard?.writeText) {
            fallback();
            return;
          }
          void navigator.clipboard.writeText(code).then(mark, fallback);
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

function Grid({ rows }: { rows: string[][] }) {
  return (
    <div className="overflow-x-auto">
      <table className="w-full text-left text-sm">
        <tbody>
          {rows.map((row) => (
            <tr key={row.join("|")} className="border-t border-line">
              {row.map((cell) => (
                <td key={cell} className="py-2 pr-4 align-top font-mono text-xs text-text">
                  {cell}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
