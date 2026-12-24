import type { RecipePrivacy } from "./types";

/** One privacy sentence, with each clause starting in sentence case. */
export function privacySummary(privacy: RecipePrivacy): string {
  const bits: string[] = [];
  bits.push(privacy.localOnly ? "Stays on this Mac" : "May leave this Mac");
  bits.push(privacy.allowWeb ? "May use the web" : "No web");
  bits.push(privacy.allowShell ? "May use the shell" : "No shell");
  if (privacy.excludeSleep) bits.push("Sleep stays out");
  if (privacy.excludeGlobalMemory) bits.push("Global memory stays out");
  return `${bits.join(". ")}.`;
}
