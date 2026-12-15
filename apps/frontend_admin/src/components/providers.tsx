"use client";

import { ThemeProvider } from "next-themes";
import { LocaleProvider } from "@/lib/i18n";

export function Providers({ children, nonce }: { children: React.ReactNode; nonce?: string }) {
  return (
    <ThemeProvider
      attribute="class"
      defaultTheme="dark"
      enableSystem={false}
      storageKey="ops.theme"
      disableTransitionOnChange
      nonce={nonce}
    >
      <LocaleProvider>{children}</LocaleProvider>
    </ThemeProvider>
  );
}
