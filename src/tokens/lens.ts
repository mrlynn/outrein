/** Confidence bands, stats, and the first token where two replies diverge. */

export interface TokenChoice {
  token: string;
  logprob: number;
}

export interface TokenRecord {
  token: string;
  logprob: number;
  probability: number;
  top: TokenChoice[];
  hint?: string | null;
}

export interface LowSpan {
  start: number;
  end: number;
  text: string;
  probability: number;
}

export interface TokenStats {
  count: number;
  meanConfidence: number;
  perplexity: number;
  lowest: LowSpan[];
}

export interface TokenLens {
  status: "ready" | "unavailable" | "off" | string;
  note?: string | null;
  capped?: boolean;
  dropped?: number;
  tokens: TokenRecord[];
  stats?: TokenStats | null;
}

export interface Divergence {
  index: number;
  leftToken: string;
  rightToken: string;
  leftProbability: number;
  rightProbability: number;
}

const HESITANT = 0.5;

export function probability(logprob: number): number {
  if (!Number.isFinite(logprob)) return 0;
  const value = Math.exp(logprob);
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

/** 0 is nearly certain. 3 is a hesitation, drawn with the heaviest underline. */
export function confidenceBand(p: number): 0 | 1 | 2 | 3 {
  if (p >= 0.85) return 0;
  if (p >= 0.5) return 1;
  if (p >= 0.2) return 2;
  return 3;
}

export function bandLabel(band: 0 | 1 | 2 | 3): string {
  switch (band) {
    case 0:
      return "Sure";
    case 1:
      return "Unsure";
    case 2:
      return "Unsure";
    case 3:
      return "Hesitated";
    default: {
      const unexpected: never = band;
      return unexpected;
    }
  }
}

export function percentLabel(p: number): string {
  const pct = Math.round(p * 100);
  return `${pct}%`;
}

export function statsOf(tokens: TokenRecord[]): TokenStats {
  if (!tokens.length) {
    return { count: 0, meanConfidence: 0, perplexity: 1, lowest: [] };
  }
  const meanLp = tokens.reduce((sum, token) => sum + token.logprob, 0) / tokens.length;
  const perplexity = Number.isFinite(meanLp) ? Math.exp(-meanLp) : 1;
  return {
    count: tokens.length,
    meanConfidence: tokens.reduce((sum, token) => sum + token.probability, 0) / tokens.length,
    perplexity: Number.isFinite(perplexity) ? perplexity : Number.MAX_VALUE,
    lowest: lowestSpans(tokens),
  };
}

function lowestSpans(tokens: TokenRecord[]): LowSpan[] {
  const spans: LowSpan[] = [];
  let index = 0;
  while (index < tokens.length) {
    if (tokens[index].probability < HESITANT) {
      const start = index;
      let end = index + 1;
      while (end < tokens.length && tokens[end].probability < HESITANT) end += 1;
      const slice = tokens.slice(start, end);
      spans.push({
        start,
        end,
        text: slice.map((token) => token.token).join(""),
        probability: Math.min(...slice.map((token) => token.probability)),
      });
      index = end;
    } else {
      index += 1;
    }
  }
  if (!spans.length && tokens.length) {
    let start = 0;
    for (let i = 1; i < tokens.length; i += 1) {
      if (tokens[i].probability < tokens[start].probability) start = i;
    }
    spans.push({
      start,
      end: start + 1,
      text: tokens[start].token,
      probability: tokens[start].probability,
    });
  }
  return spans.sort((a, b) => a.probability - b.probability).slice(0, 3);
}

/** First index where the token strings differ. A shorter reply diverges at the missing token. */
export function firstDivergence(left: TokenRecord[], right: TokenRecord[]): Divergence | null {
  const length = Math.max(left.length, right.length);
  for (let index = 0; index < length; index += 1) {
    const a = left[index];
    const b = right[index];
    const leftToken = a?.token ?? "";
    const rightToken = b?.token ?? "";
    if (leftToken !== rightToken) {
      return {
        index,
        leftToken,
        rightToken,
        leftProbability: a?.probability ?? 0,
        rightProbability: b?.probability ?? 0,
      };
    }
  }
  return null;
}

export function divergenceLabel(hit: Divergence, leftName: string, rightName: string): string {
  const left = hit.leftToken.trim() || "end";
  const right = hit.rightToken.trim() || "end";
  return `${leftName} chose “${left}” at ${percentLabel(hit.leftProbability)}. ${rightName} chose “${right}” at ${percentLabel(hit.rightProbability)}.`;
}

export const LOGPROB_EXPLAINER =
  "A log probability is how surprised the model was. A faint token was nearly certain. A heavy underline is where it hesitated.";

export const SAVED_BEFORE =
  "This reply was saved before token probabilities were recorded.";
