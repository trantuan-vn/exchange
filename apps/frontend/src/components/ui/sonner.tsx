"use client";

import { useEffect, useState } from "react";
import { CircleCheckIcon, InfoIcon, Loader2Icon, OctagonXIcon, TriangleAlertIcon } from "lucide-react";
import { useTheme } from "next-themes";
import { Toaster as Sonner, type ToasterProps } from "sonner";

const Toaster = ({ ...props }: ToasterProps) => {
  const { resolvedTheme } = useTheme();
  const [theme, setTheme] = useState<ToasterProps["theme"]>("dark");

  useEffect(() => {
    if (resolvedTheme === "light" || resolvedTheme === "dark") {
      setTheme(resolvedTheme);
    }
  }, [resolvedTheme]);

  return (
    <Sonner
      theme={theme}
      className="toaster group"
      closeButton
      richColors
      icons={{
        success: <CircleCheckIcon className="size-4 text-ok" />,
        info: <InfoIcon className="size-4 text-text-dim" />,
        warning: <TriangleAlertIcon className="size-4 text-warn" />,
        error: <OctagonXIcon className="size-4 text-danger" />,
        loading: <Loader2Icon className="size-4 animate-spin text-text-dim" />,
      }}
      toastOptions={{
        classNames: {
          toast: "backdrop-blur-xl",
          title: "text-text",
          description: "text-text-dim",
        },
      }}
      style={
        {
          "--normal-bg": "var(--surface)",
          "--normal-bg-hover": "var(--surface-2)",
          "--normal-text": "var(--text)",
          "--normal-border": "var(--line)",
          "--normal-border-hover": "var(--line)",
          "--success-bg": "var(--surface)",
          "--success-text": "var(--text)",
          "--success-border": "color-mix(in srgb, var(--ok) 45%, transparent)",
          "--error-bg": "var(--surface)",
          "--error-text": "var(--text)",
          "--error-border": "color-mix(in srgb, var(--danger) 45%, transparent)",
          "--warning-bg": "var(--surface)",
          "--warning-text": "var(--text)",
          "--warning-border": "color-mix(in srgb, var(--warn) 50%, transparent)",
          "--info-bg": "var(--surface)",
          "--info-text": "var(--text)",
          "--info-border": "var(--line)",
          "--border-radius": "var(--radius)",
        } as React.CSSProperties
      }
      {...props}
    />
  );
};

export { Toaster };
