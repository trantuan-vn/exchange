/** Integer atom helpers. Policy screens keep atoms and also show the token amount. */

export function formatAtoms(atoms: string, decimals: number): string {
  const negative = atoms.startsWith("-");
  const digits = (negative ? atoms.slice(1) : atoms).replace(/\D/g, "") || "0";
  const padded = digits.padStart(decimals + 1, "0");
  const whole = padded.slice(0, padded.length - decimals).replace(/^0+(?=\d)/, "") || "0";
  const fraction = decimals > 0 ? padded.slice(padded.length - decimals).replace(/0+$/, "") : "";
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const shown = fraction ? `${grouped}.${fraction}` : grouped;
  return negative ? `-${shown}` : shown;
}

export function formatTokenAmount(atoms: string | null | undefined, decimals: number, ticker: string): string | null {
  if (atoms == null || atoms === "" || !/^\d+$/.test(atoms)) return null;
  return `${formatAtoms(atoms, decimals)} ${ticker}`;
}
