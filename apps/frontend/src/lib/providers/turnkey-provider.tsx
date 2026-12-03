"use client";

import { TurnkeyProvider, TurnkeyProviderConfig, type CreateSubOrgParams } from "@turnkey/react-wallet-kit";
import { toast } from "sonner";

// Ethereum account created with the sub-organization for embedded-wallet signups.
const embeddedWalletParams: CreateSubOrgParams = {
  customWallet: {
    walletName: "Trading Wallet",
    walletAccounts: [
      {
        curve: "CURVE_SECP256K1",
        pathFormat: "PATH_FORMAT_BIP32",
        path: "m/44'/60'/0'/0/0",
        addressFormat: "ADDRESS_FORMAT_ETHEREUM",
      },
    ],
  },
};

const walletConnectProjectId = process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID;
const walletConnectUrl = process.env.NEXT_PUBLIC_WALLETCONNECT_PROJECT_URL || "http://localhost:3000";

const turnkeyConfig: TurnkeyProviderConfig = {
  organizationId: process.env.NEXT_PUBLIC_ORGANIZATION_ID!,
  authProxyConfigId: process.env.NEXT_PUBLIC_AUTH_PROXY_CONFIG_ID!,
  auth: {
    createSuborgParams: {
      emailOtpAuth: embeddedWalletParams,
      smsOtpAuth: embeddedWalletParams,
      passkeyAuth: embeddedWalletParams,
      oauth: embeddedWalletParams,
      // External-wallet signup still gets an embedded trading wallet in the sub-org.
      walletAuth: embeddedWalletParams,
    },
    verifyWalletOnSignup: true,
  },
  // External wallets: authenticate with them, and connect them alongside embedded wallets.
  // https://docs.turnkey.com/solutions/embedded-wallets/integration-guide/react/using-external-wallets/authentication
  // https://docs.turnkey.com/solutions/embedded-wallets/integration-guide/react/using-external-wallets/connecting
  walletConfig: {
    features: {
      auth: true,
      connecting: true,
    },
    chains: {
      ethereum: {
        native: true,
        walletConnectNamespaces: ["eip155:1"],
      },
      solana: {
        native: true,
        walletConnectNamespaces: ["solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp"],
      },
    },
    ...(walletConnectProjectId
      ? {
          walletConnect: {
            projectId: walletConnectProjectId,
            appMetadata: {
              name: "Exchange",
              description: "Trading exchange",
              url: walletConnectUrl,
              icons: [`${walletConnectUrl}/favicon.ico`],
            },
          },
        }
      : {}),
  },
};

export function TurnkeyProviderWrapper({ children }: { children: React.ReactNode }) {
  return (
    <TurnkeyProvider
      config={turnkeyConfig}
      callbacks={{
        onError: (error) => {
          console.error("Turnkey error:", error);
          const message = error instanceof Error ? error.message : "Wallet login failed";
          toast.error(message);
        },
      }}
    >
      {children}
    </TurnkeyProvider>
  );
}
