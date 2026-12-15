// Next replaces a direct `process.env.NEXT_PUBLIC_*` read with the value from
// image build time. The pod sets this only when it starts.
export function readPublicEnv(suffix: string): string | undefined {
  const value = process.env[`NEXT_PUBLIC_${suffix}`];
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}
