/** What the public page may say. Pure, so the rules about small numbers are tested. */

/** Nothing is said about a group smaller than this, so nobody is singled out. */
export const ENOUGH = 5;

/** Totals over the last 30 days, from Macs that share. */
export interface Totals {
  macs: number;
  countries: { code: string; macs: number }[];
  messages: number;
  tokens: number;
  nights: { macs: number; count: number };
  files: { macs: number; count: number };
  /** Model names without their size, such as qwen3, and the Macs that used them. */
  models: { name: string; macs: number }[];
  memory: { gb: number; macs: number }[];
}

export interface Fact {
  big: string;
  line: string;
}

export interface Facts {
  macs: number;
  countries: number;
  /** Countries with enough Macs to be named. */
  named: string[];
  facts: Fact[];
}

const WORDS_PER_TOKEN = 0.75;
const WORDS_IN_A_NOVEL = 90_000;

/** Two leading digits are plenty: 1,234,567 becomes 1.2 million. */
export function about(n: number): string {
  const digits = Math.max(0, Math.floor(Math.log10(Math.max(1, n))) - 1);
  const rounded = Math.floor(n / 10 ** digits) * 10 ** digits;
  if (rounded >= 1e9) return `${rounded / 1e9} billion`;
  if (rounded >= 1e6) return `${rounded / 1e6} million`;
  return rounded.toLocaleString("en-US");
}

const SPELLED: Record<string, string> = {
  "gpt-oss": "gpt-oss", glm: "GLM", phi: "Phi", olmo: "OLMo", qwq: "QwQ", lfm: "LFM", exaone: "EXAONE", minicpm: "MiniCPM", smollm: "SmolLM", deepseek: "DeepSeek", internlm: "InternLM", minimax: "MiniMax", mimo: "MiMo", llava: "LLaVA", "seed-oss": "Seed-OSS", tinyllama: "TinyLlama", starcoder: "StarCoder", codellama: "Code Llama", codegemma: "CodeGemma", "command-r": "Command R", openhermes: "OpenHermes",
};

/** `qwen3.5 9b` as people write it: Qwen 3.5 9B. */
export function modelTitle(name: string): string {
  if (name === "other") return "Other models";
  const [, family, version, size] = /^([a-z-]+?)(\d[\d.]*)?(?: ([\d.]+b))?$/.exec(name) ?? [];
  if (!family) return name;
  const title = SPELLED[family] ?? family[0].toUpperCase() + family.slice(1);
  return [title, version, size?.toUpperCase()].filter(Boolean).join(" ");
}

/** Null until enough Macs share to say anything at all. */
export function publicFacts(t: Totals): Facts | null {
  if (t.macs < ENOUGH) return null;
  const facts: Fact[] = [];

  const words = t.tokens * WORDS_PER_TOKEN;
  if (words >= 1000) {
    const novels = words / WORDS_IN_A_NOVEL;
    facts.push({
      big: about(words),
      line: novels >= 2 ? `words written by models at home. That is about ${about(novels)} novels.` : "words written by models at home.",
    });
  }
  if (t.messages >= 10) facts.push({ big: about(t.messages), line: "questions and jobs handed to Pip." });

  const favourite = t.models.filter((m) => m.name !== "other").sort((a, b) => b.macs - a.macs)[0];
  if (favourite && favourite.macs >= ENOUGH) facts.push({ big: modelTitle(favourite.name), line: "is the model on the most Macs." });

  let smaller = 0;
  for (const m of t.memory.filter((m) => m.gb > 0).sort((a, b) => a.gb - b.gb)) {
    smaller += m.macs;
    if (smaller >= ENOUGH) {
      facts.push({ big: `${m.gb} GB`, line: "of memory is enough. Some of these Macs have no more than that." });
      break;
    }
  }
  if (t.nights.macs >= ENOUGH) facts.push({ big: about(t.nights.count), line: "nights Pip slept on it, going over the day while its person was away." });
  if (t.files.macs >= ENOUGH) facts.push({ big: about(t.files.count), line: "times Pip read, searched or edited a file." });

  const known = t.countries.filter((c) => c.code !== "ZZ");
  return {
    macs: t.macs,
    countries: known.length,
    named: known.filter((c) => c.macs >= ENOUGH).sort((a, b) => b.macs - a.macs).map((c) => c.code),
    facts,
  };
}
