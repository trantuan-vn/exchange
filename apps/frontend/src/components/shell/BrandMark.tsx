import Link from "next/link";
import { cn } from "@/lib/utils";

export function BrandMark({
  href = "/",
  className,
  markOnly = false,
  wordmark = "Sàn giao dịch",
}: {
  href?: string | null;
  className?: string;
  markOnly?: boolean;
  wordmark?: string;
}) {
  const content = (
    <span className={cn("inline-flex items-center gap-2", className)}>
      <span
        aria-hidden
        className="relative flex h-7 w-7 shrink-0 items-end justify-center gap-0.5 rounded-md bg-brand/15 px-1.5 pb-1.5"
      >
        <span className="h-2 w-1 rounded-[1px] bg-brand/70" />
        <span className="h-3.5 w-1 rounded-[1px] bg-brand" />
        <span className="h-2.5 w-1 rounded-[1px] bg-brand/80" />
      </span>
      {!markOnly && <span className="text-sm font-medium tracking-tight text-brand">{wordmark}</span>}
    </span>
  );

  if (!href) return content;
  return (
    <Link href={href} className="shrink-0">
      {content}
    </Link>
  );
}
