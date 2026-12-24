/** Compact token counts for the context chip: 6200 → 6.2k, 8000 → 8k. */
export function formatTokens(n: number): string {
  if (!Number.isFinite(n) || n < 0) return "0";
  if (n < 1000) return String(Math.round(n));
  const k = n / 1000;
  const rounded = k >= 10 ? Math.round(k).toString() : (Math.round(k * 10) / 10).toString();
  return `${rounded.replace(/\.0$/, "")}k`;
}

export function chipLabel(used: number, window: number): string {
  return `${formatTokens(used)} of ${formatTokens(window)}`;
}
