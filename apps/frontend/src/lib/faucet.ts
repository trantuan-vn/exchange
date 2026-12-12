import { getApiUrl, getExchangeClient } from "@/lib/api";
import { useExchangeStore } from "@/lib/store";

export const testToolsEnabled = process.env.NEXT_PUBLIC_TEST_TOOLS === "1";

function testAmount(decimals: number): string {
  return BigInt(Math.floor(1000 * 10 ** decimals)).toString();
}

async function refreshBalances(): Promise<void> {
  const balances = await getExchangeClient().getBalances();
  useExchangeStore.getState().setBalances(balances);
}

/** Credit 1000 whole units of a non-custody token to the signed-in test account. */
export async function dripTestFunds(tokenTicker: string, decimals: number): Promise<void> {
  const token = getExchangeClient().rest.getSessionToken();
  if (!token) throw new Error("UNAUTHENTICATED");
  const response = await fetch(`${getApiUrl()}/api/drip`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${token}`,
    },
    body: JSON.stringify({
      type: "faucet",
      token_ticker: tokenTicker,
      amount: testAmount(decimals),
    }),
  });
  if (response.status === 404) {
    const error = new Error("UNAVAILABLE") as Error & { code?: string };
    error.code = "UNAVAILABLE";
    throw error;
  }
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as { error?: string; code?: string } | null;
    const error = new Error(body?.error || "FAILED") as Error & { code?: string };
    error.code = body?.code;
    throw error;
  }
  await refreshBalances();
}
