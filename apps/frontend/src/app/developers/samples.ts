export const LANGUAGES = [
  { id: "python", label: "Python" },
  { id: "node", label: "Node.js" },
  { id: "curl", label: "cURL" },
  { id: "go", label: "Go" },
  { id: "php", label: "PHP" },
  { id: "java", label: "Java" },
  { id: "csharp", label: "C#" },
  { id: "ruby", label: "Ruby" },
  { id: "rust", label: "Rust" },
] as const;

export type LanguageId = (typeof LANGUAGES)[number]["id"];
export type SampleKind = "rest" | "ws";

const INFO = '{"type":"all_markets"}';
const BALANCES = '{"type":"balances"}';
const ORDER =
  '{"type":"place_order","command_id":"6f1c2a40-9b3e-4d1a-8c55-2e0a9b7d4c11","market_id":"BTC/VND","side":"buy","order_type":"limit","price":"2500000000","size":"10000"}';

const TRADE_NOTE = "New UUID for each new order. The same command_id and body returns that order.";

function text(rows: string[]): string {
  return rows.join("\n");
}

function lit(value: string): string {
  return JSON.stringify(value);
}

function sq(value: string): string {
  return `'${value}'`;
}

function goRaw(value: string): string {
  return "`" + value + "`";
}

function csharpRaw(value: string): string {
  return `@"${value.replaceAll('"', '""')}"`;
}

function rustRaw(value: string): string {
  return `r#"${value}"#`;
}

function calls(note: string, invoke: (path: string, body: string) => string, indent = ""): string[] {
  return [invoke("/api/info", INFO), invoke("/api/user", BALANCES), `${indent}${note}`, invoke("/api/trade", ORDER)];
}

function pythonRest(base: string): string {
  return text([
    "import hashlib, hmac, time, urllib.request",
    "",
    `BASE = ${lit(base)}`,
    'KEY_ID = "exk_..."',
    'SECRET = bytes.fromhex("...")  # 32 bytes decoded from the hex secret',
    "",
    "def request(path, body):",
    "    raw = body.encode()",
    '    timestamp = str(int(time.time() * 1000))',
    '    window = "5000"',
    '    message = "\\n".join([',
    '        "exchange.api.v1",',
    "        KEY_ID,",
    "        timestamp,",
    "        window,",
    '        "POST",',
    "        path,",
    "        hashlib.sha256(raw).hexdigest(),",
    "    ])",
    "    signature = hmac.new(SECRET, message.encode(), hashlib.sha256).hexdigest()",
    "    call = urllib.request.Request(",
    "        BASE + path,",
    "        data=raw,",
    '        method="POST",',
    "        headers={",
    '            "Content-Type": "application/json",',
    '            "X-API-KEY": KEY_ID,',
    '            "X-API-TIMESTAMP": timestamp,',
    '            "X-API-RECV-WINDOW": window,',
    '            "X-API-SIGN": signature,',
    "        },",
    "    )",
    "    with urllib.request.urlopen(call) as response:",
    "        return response.read().decode()",
    "",
    ...calls(
      `# ${TRADE_NOTE}`,
      (path, body) => `print(request(${lit(path)}, ${sq(body)}))`
    ),
  ]);
}

function pythonWs(ws: string): string {
  return text([
    "import hashlib, hmac, json, time",
    "",
    `WS = ${lit(ws)}`,
    'KEY_ID = "exk_..."',
    'SECRET = bytes.fromhex("...")',
    "",
    "timestamp = int(time.time() * 1000)",
    'message = "\\n".join(["exchange.ws.v1", KEY_ID, str(timestamp)])',
    "signature = hmac.new(SECRET, message.encode(), hashlib.sha256).hexdigest()",
    "frame = json.dumps(",
    '    {"type": "auth_api", "key_id": KEY_ID, "timestamp": timestamp, "signature": signature},',
    '    separators=(",", ":"),',
    ")",
    "",
    "# pip install websockets",
    "# Send auth_api before a private channel. can_read is required. Window is 5000 ms.",
    "import asyncio, websockets",
    "",
    "async def main():",
    "    async with websockets.connect(WS) as socket:",
    "        await socket.send(frame)",
    '        await socket.send(\'{"type":"subscribe","channel":"user_balances"}\')',
    "        print(await socket.recv())",
    "",
    "asyncio.run(main())",
  ]);
}

function nodeRest(base: string): string {
  return text([
    'import { createHash, createHmac } from "node:crypto";',
    "",
    `const base = ${lit(base)};`,
    'const keyId = "exk_...";',
    'const secret = Buffer.from("...", "hex"); // 32 bytes, not the hex text',
    "",
    "async function request(path, body) {",
    "  const raw = Buffer.from(body);",
    "  const timestamp = Date.now().toString();",
    '  const window = "5000";',
    "  const message = [",
    '    "exchange.api.v1",',
    "    keyId,",
    "    timestamp,",
    "    window,",
    '    "POST",',
    "    path,",
    '    createHash("sha256").update(raw).digest("hex"),',
    '  ].join("\\n");',
    '  const signature = createHmac("sha256", secret).update(message).digest("hex");',
    "  const response = await fetch(base + path, {",
    '    method: "POST",',
    "    body: raw,",
    "    headers: {",
    '      "content-type": "application/json",',
    '      "X-API-KEY": keyId,',
    '      "X-API-TIMESTAMP": timestamp,',
    '      "X-API-RECV-WINDOW": window,',
    '      "X-API-SIGN": signature,',
    "    },",
    "  });",
    "  return response.json();",
    "}",
    "",
    ...calls(
      `// ${TRADE_NOTE}`,
      (path, body) => `console.log(await request(${lit(path)}, ${sq(body)}));`
    ),
  ]);
}

function nodeWs(ws: string): string {
  return text([
    'import { createHmac } from "node:crypto";',
    "",
    `const wsUrl = ${lit(ws)};`,
    'const keyId = "exk_...";',
    'const secret = Buffer.from("...", "hex");',
    "const timestamp = Date.now();",
    'const message = ["exchange.ws.v1", keyId, String(timestamp)].join("\\n");',
    'const signature = createHmac("sha256", secret).update(message).digest("hex");',
    "",
    "// Node.js 22+ has a global WebSocket. can_read is required. Window is 5000 ms.",
    "const socket = new WebSocket(wsUrl);",
    'socket.addEventListener("open", () => {',
    "  socket.send(JSON.stringify({ type: \"auth_api\", key_id: keyId, timestamp, signature }));",
    '  socket.send(JSON.stringify({ type: "subscribe", channel: "user_balances" }));',
    "});",
    'socket.addEventListener("message", (event) => console.log(event.data));',
  ]);
}

function curlRest(base: string): string {
  return text([
    "KEY_ID=exk_...",
    "SECRET_HEX=...",
    `BASE=${lit(base)}`,
    "",
    "signed_post() {",
    '  api_path="$1"',
    '  body="$2"',
    "  ts=$(($(date +%s) * 1000))",
    "  window=5000",
    "  hash=$(printf '%s' \"$body\" | openssl dgst -sha256 | awk '{print $NF}')",
    "  msg=$(printf 'exchange.api.v1\\n%s\\n%s\\n%s\\nPOST\\n%s\\n%s' \"$KEY_ID\" \"$ts\" \"$window\" \"$api_path\" \"$hash\")",
    "  sign=$(printf '%s' \"$msg\" | openssl dgst -sha256 -mac HMAC -macopt hexkey:\"$SECRET_HEX\" | awk '{print $NF}')",
    '  curl -s "$BASE$api_path" \\',
    "    -H 'content-type: application/json' \\",
    '    -H "X-API-KEY: $KEY_ID" \\',
    '    -H "X-API-TIMESTAMP: $ts" \\',
    '    -H "X-API-RECV-WINDOW: $window" \\',
    '    -H "X-API-SIGN: $sign" \\',
    '    -d "$body"',
    "}",
    "",
    ...calls(
      `# ${TRADE_NOTE}`,
      (path, body) => `signed_post ${path} ${sq(body)}`
    ),
  ]);
}

function curlWs(ws: string): string {
  return text([
    "KEY_ID=exk_...",
    "SECRET_HEX=...",
    `WS=${lit(ws)}`,
    "TS=$(($(date +%s) * 1000))",
    "MSG=$(printf 'exchange.ws.v1\\n%s\\n%s' \"$KEY_ID\" \"$TS\")",
    "SIGN=$(printf '%s' \"$MSG\" | openssl dgst -sha256 -mac HMAC -macopt hexkey:\"$SECRET_HEX\" | awk '{print $NF}')",
    'FRAME="{\\"type\\":\\"auth_api\\",\\"key_id\\":\\"$KEY_ID\\",\\"timestamp\\":$TS,\\"signature\\":\\"$SIGN\\"}"',
    "",
    "# First text frame. can_read is required. Window is 5000 ms.",
    '# printf \'%s\\n{"type":"subscribe","channel":"user_balances"}\' "$FRAME" | websocat "$WS"',
  ]);
}

function goRest(base: string): string {
  return text([
    "package main",
    "",
    "import (",
    '    "crypto/hmac"',
    '    "crypto/sha256"',
    '    "encoding/hex"',
    '    "fmt"',
    '    "io"',
    '    "net/http"',
    '    "strconv"',
    '    "strings"',
    '    "time"',
    ")",
    "",
    "const (",
    `    base      = ${lit(base)}`,
    '    keyID     = "exk_..."',
    '    secretHex = "..." // 64 hex chars, 32 bytes',
    ")",
    "",
    "func request(path, body string) (string, error) {",
    "    secret, err := hex.DecodeString(secretHex)",
    "    if err != nil {",
    "        return \"\", err",
    "    }",
    "    raw := []byte(body)",
    "    ts := strconv.FormatInt(time.Now().UnixMilli(), 10)",
    '    window := "5000"',
    "    sum := sha256.Sum256(raw)",
    "    message := strings.Join([]string{",
    '        "exchange.api.v1",',
    "        keyID,",
    "        ts,",
    "        window,",
    '        "POST",',
    "        path,",
    "        hex.EncodeToString(sum[:]),",
    '    }, "\\n")',
    "    mac := hmac.New(sha256.New, secret)",
    "    mac.Write([]byte(message))",
    "    req, err := http.NewRequest(http.MethodPost, base+path, strings.NewReader(body))",
    "    if err != nil {",
    '        return "", err',
    "    }",
    '    req.Header.Set("Content-Type", "application/json")',
    '    req.Header.Set("X-API-KEY", keyID)',
    '    req.Header.Set("X-API-TIMESTAMP", ts)',
    '    req.Header.Set("X-API-RECV-WINDOW", window)',
    '    req.Header.Set("X-API-SIGN", hex.EncodeToString(mac.Sum(nil)))',
    "    res, err := http.DefaultClient.Do(req)",
    "    if err != nil {",
    '        return "", err',
    "    }",
    "    defer res.Body.Close()",
    "    out, err := io.ReadAll(res.Body)",
    "    return string(out), err",
    "}",
    "",
    "func must(path, body string) {",
    "    out, err := request(path, body)",
    "    if err != nil {",
    "        panic(err)",
    "    }",
    "    fmt.Println(out)",
    "}",
    "",
    "func main() {",
    ...calls(
      `// ${TRADE_NOTE}`,
      (path, body) => `    must(${lit(path)}, ${goRaw(body)})`,
      "    "
    ),
    "}",
  ]);
}

function goWs(ws: string): string {
  return text([
    "package main",
    "",
    "import (",
    '    "crypto/hmac"',
    '    "crypto/sha256"',
    '    "encoding/hex"',
    '    "fmt"',
    '    "strconv"',
    '    "strings"',
    '    "time"',
    ")",
    "",
    "func main() {",
    `    wsURL := ${lit(ws)}`,
    '    keyID := "exk_..."',
    '    secret, _ := hex.DecodeString("...")',
    "    ts := time.Now().UnixMilli()",
    "    message := strings.Join([]string{",
    '        "exchange.ws.v1",',
    "        keyID,",
    "        strconv.FormatInt(ts, 10),",
    '    }, "\\n")',
    "    mac := hmac.New(sha256.New, secret)",
    "    mac.Write([]byte(message))",
    "    sign := hex.EncodeToString(mac.Sum(nil))",
    "    frame := fmt.Sprintf(",
    '        `{"type":"auth_api","key_id":"%s","timestamp":%d,"signature":"%s"}`,',
    "        keyID, ts, sign,",
    "    )",
    "    fmt.Println(wsURL)",
    "    fmt.Println(frame)",
    '    // Send frame as the first text message, then {"type":"subscribe","channel":"user_balances"}',
    "}",
  ]);
}

function phpRest(base: string): string {
  return text([
    "<?php",
    `const BASE = ${lit(base)};`,
    'const KEY_ID = "exk_...";',
    'const SECRET = "..."; // hex, decoded below',
    "",
    "function request(string $path, string $body): string {",
    "    $secret = hex2bin(SECRET);",
    "    $ts = (string) (int) round(microtime(true) * 1000);",
    '    $window = "5000";',
    '    $hash = hash("sha256", $body);',
    '    $message = implode("\\n", ["exchange.api.v1", KEY_ID, $ts, $window, "POST", $path, $hash]);',
    '    $sign = hash_hmac("sha256", $message, $secret);',
    "    $ch = curl_init(BASE . $path);",
    "    curl_setopt_array($ch, [",
    "        CURLOPT_POST => true,",
    "        CURLOPT_POSTFIELDS => $body,",
    "        CURLOPT_RETURNTRANSFER => true,",
    "        CURLOPT_HTTPHEADER => [",
    '            "Content-Type: application/json",',
    '            "X-API-KEY: " . KEY_ID,',
    '            "X-API-TIMESTAMP: $ts",',
    '            "X-API-RECV-WINDOW: $window",',
    '            "X-API-SIGN: $sign",',
    "        ],",
    "    ]);",
    "    $out = curl_exec($ch);",
    "    curl_close($ch);",
    "    return (string) $out;",
    "}",
    "",
    ...calls(
      `// ${TRADE_NOTE}`,
      (path, body) => `echo request(${lit(path)}, ${sq(body)}), PHP_EOL;`
    ),
  ]);
}

function phpWs(ws: string): string {
  return text([
    "<?php",
    `const WS = ${lit(ws)};`,
    'const KEY_ID = "exk_...";',
    '$secret = hex2bin("...");',
    "$timestamp = (int) round(microtime(true) * 1000);",
    '$message = implode("\\n", ["exchange.ws.v1", KEY_ID, (string) $timestamp]);',
    '$signature = hash_hmac("sha256", $message, $secret);',
    "$frame = json_encode([",
    '    "type" => "auth_api",',
    '    "key_id" => KEY_ID,',
    '    "timestamp" => $timestamp,',
    '    "signature" => $signature,',
    "], JSON_UNESCAPED_SLASHES);",
    "",
    "// First text frame on WS. can_read is required. Window is 5000 ms.",
    '// Then {"type":"subscribe","channel":"user_balances"}',
    "echo WS, PHP_EOL;",
    "echo $frame, PHP_EOL;",
  ]);
}

function javaRest(base: string): string {
  return text([
    "import java.net.URI;",
    "import java.net.http.HttpClient;",
    "import java.net.http.HttpRequest;",
    "import java.net.http.HttpResponse;",
    "import java.nio.charset.StandardCharsets;",
    "import java.security.MessageDigest;",
    "import java.time.Instant;",
    "import java.util.HexFormat;",
    "import javax.crypto.Mac;",
    "import javax.crypto.spec.SecretKeySpec;",
    "",
    "public class ApiExample {",
    `    static final String BASE = ${lit(base)};`,
    '    static final String KEY_ID = "exk_...";',
    '    static final String SECRET_HEX = "...";',
    "",
    "    public static void main(String[] args) throws Exception {",
    ...calls(
      `// ${TRADE_NOTE}`,
      (path, body) => `        System.out.println(request(${lit(path)}, """\n${body}"""));`,
      "        "
    ),
    "    }",
    "",
    "    static String request(String path, String body) throws Exception {",
    "        byte[] raw = body.getBytes(StandardCharsets.UTF_8);",
    "        String timestamp = Long.toString(Instant.now().toEpochMilli());",
    '        String window = "5000";',
    '        String hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(raw));',
    '        String message = String.join("\\n", "exchange.api.v1", KEY_ID, timestamp, window, "POST", path, hash);',
    '        Mac mac = Mac.getInstance("HmacSHA256");',
    '        mac.init(new SecretKeySpec(HexFormat.of().parseHex(SECRET_HEX), "HmacSHA256"));',
    "        String sign = HexFormat.of().formatHex(mac.doFinal(message.getBytes(StandardCharsets.UTF_8)));",
    "        HttpRequest call = HttpRequest.newBuilder(URI.create(BASE + path))",
    '            .header("Content-Type", "application/json")',
    '            .header("X-API-KEY", KEY_ID)',
    '            .header("X-API-TIMESTAMP", timestamp)',
    '            .header("X-API-RECV-WINDOW", window)',
    '            .header("X-API-SIGN", sign)',
    "            .POST(HttpRequest.BodyPublishers.ofByteArray(raw))",
    "            .build();",
    "        return HttpClient.newHttpClient().send(call, HttpResponse.BodyHandlers.ofString()).body();",
    "    }",
    "}",
  ]);
}

function javaWs(ws: string): string {
  return text([
    "import java.nio.charset.StandardCharsets;",
    "import java.time.Instant;",
    "import java.util.HexFormat;",
    "import javax.crypto.Mac;",
    "import javax.crypto.spec.SecretKeySpec;",
    "",
    "public class WsExample {",
    `    static final String WS = ${lit(ws)};`,
    '    static final String KEY_ID = "exk_...";',
    '    static final String SECRET_HEX = "...";',
    "",
    "    public static void main(String[] args) throws Exception {",
    "        long timestamp = Instant.now().toEpochMilli();",
    '        String message = String.join("\\n", "exchange.ws.v1", KEY_ID, Long.toString(timestamp));',
    '        Mac mac = Mac.getInstance("HmacSHA256");',
    '        mac.init(new SecretKeySpec(HexFormat.of().parseHex(SECRET_HEX), "HmacSHA256"));',
    "        String sign = HexFormat.of().formatHex(mac.doFinal(message.getBytes(StandardCharsets.UTF_8)));",
    "        String frame = \"{\"",
    '            + "\\"type\\":\\"auth_api\\","',
    '            + "\\"key_id\\":\\"" + KEY_ID + "\\","',
    '            + "\\"timestamp\\":" + timestamp + ","',
    '            + "\\"signature\\":\\"" + sign + "\\"}\";',
    "        System.out.println(WS);",
    "        System.out.println(frame);",
    "        // First text frame. Then {\"type\":\"subscribe\",\"channel\":\"user_balances\"}",
    "    }",
    "}",
  ]);
}

function csharpRest(base: string): string {
  return text([
    "using System.Net.Http.Headers;",
    "using System.Security.Cryptography;",
    "using System.Text;",
    "",
    `const string BaseUrl = ${lit(base)};`,
    'const string KeyId = "exk_...";',
    'const string SecretHex = "...";',
    "",
    "static async Task<string> Request(string path, string body)",
    "{",
    "    var secret = Convert.FromHexString(SecretHex);",
    "    var raw = Encoding.UTF8.GetBytes(body);",
    "    var timestamp = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds().ToString();",
    '    const string window = "5000";',
    "    var hash = Convert.ToHexString(SHA256.HashData(raw)).ToLowerInvariant();",
    '    var message = string.Join(\'\\n\', "exchange.api.v1", KeyId, timestamp, window, "POST", path, hash);',
    "    var sign = Convert.ToHexString(HMACSHA256.HashData(secret, Encoding.UTF8.GetBytes(message))).ToLowerInvariant();",
    "    using var client = new HttpClient();",
    "    using var request = new HttpRequestMessage(HttpMethod.Post, BaseUrl + path);",
    "    request.Content = new ByteArrayContent(raw);",
    '    request.Content.Headers.ContentType = new MediaTypeHeaderValue("application/json");',
    '    request.Headers.TryAddWithoutValidation("X-API-KEY", KeyId);',
    '    request.Headers.TryAddWithoutValidation("X-API-TIMESTAMP", timestamp);',
    '    request.Headers.TryAddWithoutValidation("X-API-RECV-WINDOW", window);',
    '    request.Headers.TryAddWithoutValidation("X-API-SIGN", sign);',
    "    var response = await client.SendAsync(request);",
    "    return await response.Content.ReadAsStringAsync();",
    "}",
    "",
    ...calls(
      `// ${TRADE_NOTE}`,
      (path, body) => `Console.WriteLine(await Request(${lit(path)}, ${csharpRaw(body)}));`
    ),
  ]);
}

function csharpWs(ws: string): string {
  return text([
    "using System.Security.Cryptography;",
    "using System.Text;",
    "",
    `const string WsUrl = ${lit(ws)};`,
    'const string KeyId = "exk_...";',
    "var secret = Convert.FromHexString(\"...\");",
    "var timestamp = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();",
    'var message = string.Join(\'\\n\', "exchange.ws.v1", KeyId, timestamp.ToString());',
    "var sign = Convert.ToHexString(HMACSHA256.HashData(secret, Encoding.UTF8.GetBytes(message))).ToLowerInvariant();",
    "var frame = \"{\"",
    '    + "\\"type\\":\\"auth_api\\","',
    '    + "\\"key_id\\":\\"" + KeyId + "\\","',
    '    + "\\"timestamp\\":" + timestamp + ","',
    '    + "\\"signature\\":\\"" + sign + "\\"}\";',
    "Console.WriteLine(WsUrl);",
    "Console.WriteLine(frame);",
    "// First text frame. Then {\"type\":\"subscribe\",\"channel\":\"user_balances\"}",
  ]);
}

function rubyRest(base: string): string {
  return text([
    'require "net/http"',
    'require "openssl"',
    "",
    `BASE = ${lit(base)}`,
    'KEY_ID = "exk_..."',
    'SECRET = ["..."].pack("H*")',
    "",
    "def request(path, body)",
    "  raw = body",
    "  timestamp = (Time.now.to_f * 1000).to_i.to_s",
    '  window = "5000"',
    "  hash = OpenSSL::Digest::SHA256.hexdigest(raw)",
    '  message = ["exchange.api.v1", KEY_ID, timestamp, window, "POST", path, hash].join("\\n")',
    '  sign = OpenSSL::HMAC.hexdigest("SHA256", SECRET, message)',
    "  uri = URI(BASE + path)",
    "  http = Net::HTTP.new(uri.host, uri.port)",
    "  http.use_ssl = uri.scheme == \"https\"",
    "  req = Net::HTTP::Post.new(uri)",
    '  req["Content-Type"] = "application/json"',
    '  req["X-API-KEY"] = KEY_ID',
    '  req["X-API-TIMESTAMP"] = timestamp',
    '  req["X-API-RECV-WINDOW"] = window',
    '  req["X-API-SIGN"] = sign',
    "  req.body = raw",
    "  http.request(req).body",
    "end",
    "",
    ...calls(
      `# ${TRADE_NOTE}`,
      (path, body) => `puts request(${lit(path)}, ${sq(body)})`
    ),
  ]);
}

function rubyWs(ws: string): string {
  return text([
    'require "json"',
    'require "openssl"',
    "",
    `WS = ${lit(ws)}`,
    'KEY_ID = "exk_..."',
    'SECRET = ["..."].pack("H*")',
    "timestamp = (Time.now.to_f * 1000).to_i",
    'message = ["exchange.ws.v1", KEY_ID, timestamp.to_s].join("\\n")',
    'signature = OpenSSL::HMAC.hexdigest("SHA256", SECRET, message)',
    "frame = JSON.generate({",
    '  type: "auth_api",',
    "  key_id: KEY_ID,",
    "  timestamp: timestamp,",
    "  signature: signature,",
    "})",
    "",
    "# First text frame on WS. can_read is required. Window is 5000 ms.",
    '# Then {"type":"subscribe","channel":"user_balances"}',
    "puts frame",
  ]);
}

function rustRest(base: string): string {
  return text([
    '// hmac = "0.12", sha2 = "0.10", hex = "0.4", ureq = "2"',
    "use hmac::{Hmac, Mac};",
    "use sha2::{Digest, Sha256};",
    "use std::time::{SystemTime, UNIX_EPOCH};",
    "",
    "type HmacSha256 = Hmac<Sha256>;",
    "",
    "fn request(path: &str, body: &str) -> Result<String, Box<dyn std::error::Error>> {",
    `    let base = ${lit(base)};`,
    '    let key_id = "exk_...";',
    '    let secret = hex::decode("...")?;',
    "    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis().to_string();",
    '    let window = "5000";',
    "    let hash = hex::encode(Sha256::digest(body.as_bytes()));",
    '    let message = format!("exchange.api.v1\\n{key_id}\\n{timestamp}\\n{window}\\nPOST\\n{path}\\n{hash}");',
    "    let mut mac = HmacSha256::new_from_slice(&secret)?;",
    "    mac.update(message.as_bytes());",
    "    let sign = hex::encode(mac.finalize().into_bytes());",
    "    let response = ureq::post(&format!(\"{base}{path}\"))",
    '        .set("content-type", "application/json")',
    '        .set("X-API-KEY", key_id)',
    '        .set("X-API-TIMESTAMP", &timestamp)',
    '        .set("X-API-RECV-WINDOW", window)',
    '        .set("X-API-SIGN", &sign)',
    "        .send_string(body)?",
    "        .into_string()?;",
    "    Ok(response)",
    "}",
    "",
    "fn main() -> Result<(), Box<dyn std::error::Error>> {",
    ...calls(
      `// ${TRADE_NOTE}`,
      (path, body) => `    println!("{}", request(${lit(path)}, ${rustRaw(body)})?);`,
      "    "
    ),
    "    Ok(())",
    "}",
  ]);
}

function rustWs(ws: string): string {
  return text([
    '// hmac = "0.12", sha2 = "0.10", hex = "0.4"',
    "use hmac::{Hmac, Mac};",
    "use sha2::Sha256;",
    "use std::time::{SystemTime, UNIX_EPOCH};",
    "",
    "type HmacSha256 = Hmac<Sha256>;",
    "",
    "fn main() -> Result<(), Box<dyn std::error::Error>> {",
    `    let ws_url = ${lit(ws)};`,
    '    let key_id = "exk_...";',
    '    let secret = hex::decode("...")?;',
    "    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();",
    '    let message = format!("exchange.ws.v1\\n{key_id}\\n{timestamp}");',
    "    let mut mac = HmacSha256::new_from_slice(&secret)?;",
    "    mac.update(message.as_bytes());",
    "    let sign = hex::encode(mac.finalize().into_bytes());",
    "    let frame = format!(",
    '        r#"{{"type":"auth_api","key_id":"{key_id}","timestamp":{timestamp},"signature":"{sign}"}}"#',
    "    );",
    "    println!(\"{ws_url}\");",
    "    println!(\"{frame}\");",
    "    // First text frame. Then {\"type\":\"subscribe\",\"channel\":\"user_balances\"}",
    "    Ok(())",
    "}",
  ]);
}

const SAMPLES: Record<LanguageId, Record<SampleKind, (base: string, ws: string) => string>> = {
  python: { rest: (base) => pythonRest(base), ws: (_base, ws) => pythonWs(ws) },
  node: { rest: (base) => nodeRest(base), ws: (_base, ws) => nodeWs(ws) },
  curl: { rest: (base) => curlRest(base), ws: (_base, ws) => curlWs(ws) },
  go: { rest: (base) => goRest(base), ws: (_base, ws) => goWs(ws) },
  php: { rest: (base) => phpRest(base), ws: (_base, ws) => phpWs(ws) },
  java: { rest: (base) => javaRest(base), ws: (_base, ws) => javaWs(ws) },
  csharp: { rest: (base) => csharpRest(base), ws: (_base, ws) => csharpWs(ws) },
  ruby: { rest: (base) => rubyRest(base), ws: (_base, ws) => rubyWs(ws) },
  rust: { rest: (base) => rustRest(base), ws: (_base, ws) => rustWs(ws) },
};

export function codeSample(language: LanguageId, kind: SampleKind, base: string, ws: string): string {
  return SAMPLES[language][kind](base, ws);
}
