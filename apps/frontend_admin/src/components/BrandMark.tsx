import { cn } from "@/lib/utils";

export function BrandMark({
  wordmark,
  caption,
  className,
  markOnly = false,
}: {
  wordmark: string;
  caption?: string;
  className?: string;
  markOnly?: boolean;
}) {
  return (
    <span className={cn("inline-flex min-w-0 items-center gap-2", className)}>
      <span
        aria-hidden
        className="relative flex h-7 w-7 shrink-0 items-end justify-center gap-0.5 rounded-md bg-brand/15 px-1.5 pb-1.5"
      >
        <span className="h-2 w-1 rounded-[1px] bg-brand/70" />
        <span className="h-3.5 w-1 rounded-[1px] bg-brand" />
        <span className="h-2.5 w-1 rounded-[1px] bg-brand/80" />
      </span>
      {!markOnly && (
        <span className="min-w-0">
          <span className="block truncate text-sm font-medium tracking-tight text-brand">{wordmark}</span>
          {caption && <span className="block truncate text-[11px] text-text-dim">{caption}</span>}
        </span>
      )}
    </span>
  );
}
