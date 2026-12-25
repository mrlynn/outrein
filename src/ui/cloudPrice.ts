import type { ModelEntry } from "../api";
import { dollars, perMillion } from "./dollars";

type Priced = Pick<ModelEntry, "price">;

const free = (p: NonNullable<ModelEntry["price"]>) => p.prompt === 0 && p.completion === 0;

/** "$0.075 to read and $0.40 to write a million tokens". Null for a model that costs nothing to use here. */
export function priceLine({ price }: Priced): string | null {
  if (!price) return null;
  return free(price) ? "free" : `${perMillion(price.prompt)} to read and ${perMillion(price.completion)} to write a million tokens`;
}

/** The same where there is little room: "$0.075 in, $0.40 out". */
export function shortPrice({ price }: Priced): string | null {
  if (!price) return null;
  return free(price) ? "free" : `${perMillion(price.prompt)} in, ${perMillion(price.completion)} out`;
}

/**
 * Tokens read and written in one try at a job, on average. Measured on 24
 * December 2026 with GLM 5.3 Flash and GLM 5.3. Models that think more write more.
 */
const KIT_TOKENS: Record<string, [read: number, wrote: number]> = {
  engineering: [28_000, 5_000],
  video: [10_000, 3_000],
  knowledge: [8_500, 800],
  writing: [6_000, 700],
  science: [6_000, 500],
};

/** "about 3 cents": a guess at what testing a model on a kit costs. Null when it costs nothing or nobody knows. */
export function testCost({ price }: Priced, kit: string, jobs: number, tries: number): string | null {
  const tokens = KIT_TOKENS[kit];
  if (!price || !tokens || free(price)) return null;
  const sum = dollars(((tokens[0] * price.prompt + tokens[1] * price.completion) / 1e6) * jobs * tries);
  return sum.startsWith("less") ? sum : `about ${sum}`;
}
