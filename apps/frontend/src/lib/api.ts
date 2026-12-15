/**
 * Exchange API client singleton
 */

"use client";

import { ExchangeClient } from "@exchange/sdk";
import { readPublicEnv } from "./public-env";

let _exchange: ExchangeClient | null = null;

export function getApiUrl(): string {
  if (typeof window !== "undefined") {
    const injected = (window as Window & { __NEXT_PUBLIC_API_URL__?: string }).__NEXT_PUBLIC_API_URL__;
    if (injected) return injected;
  }
  return readPublicEnv("API_URL") || process.env.NEXT_PUBLIC_API_URL || "http://localhost:8888";
}

/**
 * Get or create the singleton ExchangeClient instance.
 * Lazily initializes to avoid SSR issues with environment variables.
 */
export function getExchangeClient(): ExchangeClient {
  if (!_exchange) {
    _exchange = new ExchangeClient(getApiUrl());
  }
  return _exchange;
}
