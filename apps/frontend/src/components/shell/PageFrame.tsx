import { cn } from "@/lib/utils";

/** Shared horizontal measure for the header, page body, and footer. */
export const pageFrameClass = "mx-auto w-full max-w-[1600px] px-4 sm:px-6 lg:px-8";

export function PageFrame({
  icon,
  title,
  lead,
  actions,
  fill = false,
  children,
}: {
  icon?: React.ReactNode;
  title: string;
  lead?: React.ReactNode;
  actions?: React.ReactNode;
  /** Stretch the body so a panel can fill the space between header and footer. */
  fill?: boolean;
  children: React.ReactNode;
}) {
  return (
    <main className={cn(pageFrameClass, "flex flex-col py-6 md:py-7", fill && "min-h-0 flex-1")}>
      <div className="flex flex-col gap-4 border-b border-line pb-5 sm:flex-row sm:items-end sm:justify-between">
        <div className="min-w-0">
          <h1 className="inline-flex items-center gap-2.5 text-lg font-medium tracking-tight text-text">
            {icon ? (
              <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-brand/15 text-brand [&>svg]:h-4 [&>svg]:w-4">
                {icon}
              </span>
            ) : null}
            {title}
          </h1>
          {lead ? <div className="mt-2 max-w-3xl text-sm leading-6 text-text-dim">{lead}</div> : null}
        </div>
        {actions ? <div className="w-full shrink-0 sm:w-auto">{actions}</div> : null}
      </div>
      <div className={cn("mt-5", fill && "flex min-h-0 flex-1 flex-col")}>{children}</div>
    </main>
  );
}
