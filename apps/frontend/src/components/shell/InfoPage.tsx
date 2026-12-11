import { cn } from "@/lib/utils";

export function InfoPage({
  icon,
  title,
  lead,
  wide = false,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  lead: React.ReactNode;
  wide?: boolean;
  children: React.ReactNode;
}) {
  return (
    <main className={cn("mx-auto w-full px-4 py-8 md:py-10", wide ? "max-w-4xl" : "max-w-3xl")}>
      <h1 className="inline-flex items-center gap-2 text-xl text-text">
        {icon}
        {title}
      </h1>
      <div className="mt-2 max-w-2xl text-sm leading-6 text-text-dim">{lead}</div>
      <div className="mt-8">{children}</div>
    </main>
  );
}
