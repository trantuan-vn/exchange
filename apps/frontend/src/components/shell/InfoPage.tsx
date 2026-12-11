import { PageFrame } from "./PageFrame";

export function InfoPage({
  icon,
  title,
  lead,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  lead: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <PageFrame icon={icon} title={title} lead={lead}>
      {children}
    </PageFrame>
  );
}
