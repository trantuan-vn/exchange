import { NextRequest, NextResponse } from "next/server";

export const dynamic = "force-dynamic";

const MAX_BODY = 1_048_576;
const REQUEST_HEADERS = ["accept", "content-type", "authorization"];

function upstreamBase(): string | undefined {
  const value = process.env.OPS_UPSTREAM?.trim();
  return value ? value.replace(/\/$/, "") : undefined;
}

function opsPath(parts: string[]): string | undefined {
  if (parts.length === 0 || parts.length > 8) return undefined;
  for (const part of parts) {
    if (part === "" || part === "." || part === ".." || /[\\/?#]/.test(part)) return undefined;
  }
  return parts.map((part) => encodeURIComponent(part)).join("/");
}

function browserAllowed(request: NextRequest): boolean {
  const site = request.headers.get("sec-fetch-site");
  if (site === "cross-site") return false;
  const origin = request.headers.get("origin");
  if (origin) {
    let originHost = "";
    try {
      originHost = new URL(origin).host;
    } catch {
      return false;
    }
    const forwarded = request.headers.get("x-forwarded-host") || request.headers.get("host") || "";
    const host = forwarded.split(",")[0]?.trim();
    if (!host || originHost !== host) return false;
  }
  if (process.env.OPS_SAME_ORIGIN?.trim() === "require" && site !== "same-origin") return false;
  return true;
}

async function forward(request: NextRequest, path: string[]) {
  const base = upstreamBase();
  const suffix = opsPath(path);
  if (!base || !suffix) return NextResponse.json({ code: "OPS_UNAVAILABLE" }, { status: 502 });
  if (!browserAllowed(request)) return NextResponse.json({ code: "OPS_FORBIDDEN" }, { status: 403 });

  const declared = Number(request.headers.get("content-length") || "0");
  if (Number.isFinite(declared) && declared > MAX_BODY) {
    return NextResponse.json({ code: "OPS_UNAVAILABLE" }, { status: 413 });
  }
  const hasBody = request.method !== "GET" && request.method !== "HEAD";
  const body = hasBody ? await request.arrayBuffer() : undefined;
  if (body && body.byteLength > MAX_BODY) {
    return NextResponse.json({ code: "OPS_UNAVAILABLE" }, { status: 413 });
  }

  const headers = new Headers();
  for (const name of REQUEST_HEADERS) {
    const value = request.headers.get(name);
    if (value) headers.set(name, value);
  }
  const target = new URL(`${base}/ops/${suffix}`);
  target.search = request.nextUrl.search;
  let response: Response;
  try {
    response = await fetch(target, {
      method: request.method,
      headers,
      body,
      redirect: "manual",
    });
  } catch {
    return NextResponse.json({ code: "OPS_UNAVAILABLE" }, { status: 502 });
  }
  if (response.status >= 300 && response.status < 400) {
    return NextResponse.json({ code: "OPS_UNAVAILABLE" }, { status: 502 });
  }
  const out = new Headers();
  const type = response.headers.get("content-type");
  if (type) out.set("content-type", type);
  return new NextResponse(response.body, { status: response.status, headers: out });
}

type Context = { params: Promise<{ path: string[] }> };

async function handle(request: NextRequest, context: Context) {
  const { path } = await context.params;
  return forward(request, path);
}

export const GET = handle;
export const POST = handle;
export const PUT = handle;
export const PATCH = handle;
export const DELETE = handle;
