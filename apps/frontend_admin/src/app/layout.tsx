import "./globals.css";
import type { Metadata } from "next";

export const metadata: Metadata = { title: "Cổng nhân sự" };

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="vi">
      <body className="antialiased">{children}</body>
    </html>
  );
}
