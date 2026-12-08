"use client";

import { useEffect, useState } from "react";
import QRCode from "qrcode";

/** Square QR for a deposit address or memo. Skipped when the browser cannot draw. */
export function DepositQr({ value, label }: { value: string; label: string }) {
  const [dataUrl, setDataUrl] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    QRCode.toDataURL(value, {
      errorCorrectionLevel: "M",
      margin: 1,
      width: 168,
      color: { dark: "#E8EEE9", light: "#171C19" },
    })
      .then((url) => {
        if (!cancelled) setDataUrl(url);
      })
      .catch(() => {
        if (!cancelled) setDataUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [value]);

  if (!dataUrl) return null;
  return (
    <figure className="inline-block">
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img src={dataUrl} alt={label} width={168} height={168} className="rounded-md border border-line" />
      <figcaption className="mt-1 text-center text-xs text-text-dim">{label}</figcaption>
    </figure>
  );
}
