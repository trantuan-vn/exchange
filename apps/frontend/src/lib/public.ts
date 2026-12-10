"use client";

import { getApiUrl } from "@/lib/api";

export async function publicGet(path: string, token?: string): Promise<Response> {
  const headers: Record<string, string> = {};
  if (token) headers.Authorization = `Bearer ${token}`;
  return fetch(`${getApiUrl()}${path}`, { headers, cache: "no-store" });
}
