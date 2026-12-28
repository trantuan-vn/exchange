import "./globals.css";
import type { Metadata } from "next";
import { Geist, Geist_Mono } from "next/font/google";
import Script from "next/script";
import { headers } from "next/headers";
import { connection } from "next/server";
import { Providers } from "@/components/providers";
import { readPublicEnv } from "@/lib/public-env";

const geistSans = Geist({
  variable: "--font-geist-sans",
  subsets: ["latin", "latin-ext"],
});

const geistMono = Geist_Mono({
  variable: "--font-geist-mono",
  subsets: ["latin", "latin-ext"],
});

export const metadata: Metadata = {
  title: "Cổng nhân sự",
  icons: { icon: [{ url: "/favicon-vi.svg", type: "image/svg+xml" }] },
};

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  await connection();
  const nonce = (await headers()).get("x-nonce") ?? undefined;
  const sameOrigin = Boolean(process.env.OPS_UPSTREAM?.trim());
  const opsUrl = sameOrigin ? undefined : readPublicEnv("OPS_BASE_URL");
  const venue = process.env["OPS_VENUE"]?.trim().toLowerCase();
  const lines = [
    sameOrigin
      ? "window.__OPS_SAME_ORIGIN__=true;"
      : opsUrl
        ? `window.__NEXT_PUBLIC_OPS_BASE_URL__=${JSON.stringify(opsUrl)};`
        : "",
    venue ? `window.__OPS_VENUE__=${JSON.stringify(venue)};` : "",
  ].filter(Boolean);
  const script = lines.join("");
  return (
    <html lang="vi" suppressHydrationWarning>
      <body className={`${geistSans.variable} ${geistMono.variable} ${geistSans.className} font-sans antialiased`}>
        {script ? (
          <Script
            id="exchange-ops-env"
            nonce={nonce}
            strategy="beforeInteractive"
            dangerouslySetInnerHTML={{ __html: script }}
          />
        ) : null}
        <Providers nonce={nonce}>{children}</Providers>
      </body>
    </html>
  );
}
