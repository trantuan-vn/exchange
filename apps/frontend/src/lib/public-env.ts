// Next replaces a direct `process.env.NEXT_PUBLIC_*` read with the value from
// image build time. The cluster sets that variable only when the pod starts,
// so the key has to be computed or the browser keeps calling localhost:8888.
export function readPublicEnv(suffix: string): string | undefined {
  const value = process.env[`NEXT_PUBLIC_${suffix}`];
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}
