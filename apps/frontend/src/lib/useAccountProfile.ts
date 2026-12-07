"use client";

import { useEffect } from "react";
import { ApiError } from "@exchange/sdk";
import { useExchangeClient } from "@/lib/hooks/useExchangeClient";
import { useExchangeStore } from "@/lib/store";
import { shortenName } from "@/lib/money";

export function useAccountProfile() {
  const client = useExchangeClient();
  const isAuthenticated = useExchangeStore((state) => state.isAuthenticated);
  const setAccountProfile = useExchangeStore((state) => state.setAccountProfile);

  useEffect(() => {
    if (!isAuthenticated) return;
    let cancelled = false;
    setAccountProfile({
      status: null,
      partyKind: null,
      displayName: null,
      kycGate: "loading",
      closeOnly: null,
    });
    void (async () => {
      try {
        const app = await client.rest.getKycApplication();
        if (cancelled) return;
        const name = app.fields.full_name || app.fields.legal_name || null;
        const closeOnly =
          typeof app.close_only === "boolean"
            ? app.close_only
            : typeof app.close_position === "boolean"
              ? app.close_position
              : null;
        setAccountProfile({
          status: app.status,
          partyKind: app.party_kind,
          displayName: name ? shortenName(name) : null,
          kycGate: "ready",
          closeOnly,
        });
      } catch (error) {
        if (cancelled) return;
        const disabled = error instanceof ApiError && (error.code === "KYC_DISABLED" || error.status === 503);
        setAccountProfile({
          status: null,
          partyKind: null,
          displayName: null,
          kycGate: disabled ? "disabled" : "ready",
          closeOnly: null,
        });
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [client, isAuthenticated, setAccountProfile]);
}
