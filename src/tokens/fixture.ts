import { probability, statsOf, type TokenChoice, type TokenLens, type TokenRecord } from "./lens";

function choice(token: string, logprob: number): TokenChoice {
  return { token, logprob };
}

function token(text: string, logprob: number, top: TokenChoice[], hint?: string): TokenRecord {
  return {
    token: text,
    logprob,
    probability: probability(logprob),
    top,
    hint,
  };
}

const sydneyTop = [
  choice(" Canberra", -0.4),
  choice(" Sydney", -1.7),
  choice(" Melbourne", -2.1),
  choice(" Perth", -2.8),
  choice(" Adelaide", -3.2),
];

/** The capital example from the design review. Sydney is the hesitant token. */
export function capitalTokens(chosen: " Sydney" | " Canberra"): TokenRecord[] {
  const city = chosen === " Sydney" ? -1.7 : -0.4;
  const cityTop = chosen === " Sydney" ? sydneyTop : [...sydneyTop].sort((a, b) => b.logprob - a.logprob);
  return [
    token("The", -0.05, [choice("The", -0.05), choice("Australia", -3.1)]),
    token(" capital", -0.15, [choice(" capital", -0.15), choice(" city", -2.4)]),
    token(" of", -0.08, [choice(" of", -0.08), choice(" city", -3.4)]),
    token(" Australia", -0.35, [choice(" Australia", -0.35), choice(" the", -2.2)]),
    token(" is", -0.12, [choice(" is", -0.12), choice(" was", -2.6)]),
    token(chosen, city, cityTop, chosen === " Sydney" ? "name" : undefined),
    token(".", -0.02, [choice(".", -0.02), choice(",", -3.8)]),
  ];
}

export function capitalLens(chosen: " Sydney" | " Canberra" = " Sydney"): TokenLens {
  const tokens = capitalTokens(chosen);
  return {
    status: "ready",
    note: null,
    capped: false,
    dropped: 0,
    tokens,
    stats: statsOf(tokens),
  };
}

export const SYDNEY_INDEX = 5;
