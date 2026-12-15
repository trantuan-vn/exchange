import "@/styles/globals.css";
import { Geist, Geist_Mono } from "next/font/google";
import Script from "next/script";
import { connection } from "next/server";
import { Providers } from "@/lib/providers";
import { readPublicEnv } from "@/lib/public-env";
import { Toaster } from "@/components/ui/sonner";
import { AppShell } from "@/components/shell/AppShell";

const geistSans = Geist({
  variable: "--font-geist-sans",
  subsets: ["latin", "latin-ext"],
});

const geistMono = Geist_Mono({
  variable: "--font-geist-mono",
  subsets: ["latin", "latin-ext"],
});

export const metadata = {
  title: "Sàn giao dịch",
  description: "Sàn giao dịch tài sản mã hóa bằng VND",
  icons: {
    apple: [{ url: "/apple-icon", type: "image/png" }],
  },
};

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  // Read the pod env on each request. A static page would freeze the build-time URL.
  await connection();
  const apiUrl = readPublicEnv("API_URL");
  return (
    <html lang="vi" suppressHydrationWarning>
      <body className={`${geistSans.variable} ${geistMono.variable} ${geistSans.className} font-sans antialiased`}>
        {apiUrl ? (
          <Script
            id="exchange-public-env"
            strategy="beforeInteractive"
            dangerouslySetInnerHTML={{
              __html: `window.__NEXT_PUBLIC_API_URL__=${JSON.stringify(apiUrl)};`,
            }}
          />
        ) : null}
        <Providers>
          <AppShell>{children}</AppShell>
          <Toaster position="bottom-right" />
        </Providers>
      </body>
    </html>
  );
}
