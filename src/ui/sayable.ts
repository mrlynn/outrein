/** What of a reply is said aloud. The Mac and the phone both read this way. */

/** A reply the way a person would read it out: no symbols, code or addresses. */
export function plainWords(markdown: string): string {
  let t = markdown.replace(/^ {0,3}(```+|~~~+)[^\n]*\n[\s\S]*?(?:^ {0,3}\1[^\n]*$|$(?![\s\S]))/gm, "\nThe code is on screen.\n");
  t = t.replace(/\$\$[\s\S]*?\$\$/g, "\nThe formula is on screen.\n");
  // A table: a header, a row of dashes, and the rows under it.
  t = t.replace(/^[^\n]*\|[^\n]*\n[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-*:?[ \t]*)+(?:\n[^\n]*\|[^\n]*)*/gm, "\nThe table is on screen.\n");
  const code: string[] = [];
  // Set aside, so stars and underscores in names of things survive.
  t = t.replace(/`([^`\n]+)`/g, (_, c: string) => `\u0000${code.push(c) - 1}\u0000`);
  t = t
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/<?https?:\/\/[^\s>)]+>?/g, "a link")
    .replace(/<\/?[a-z][^>\n]*>/gi, "")
    .replace(/(\*\*|__)(?=\S)([\s\S]*?\S)\1/g, "$2")
    .replace(/(^|[^\w*])[*_](?=\S)([^*_\n]*\S)[*_](?![\w*])/g, "$1$2")
    .replace(/~~([^~\n]+)~~/g, "$1")
    // Bold that isn't closed yet.
    .replace(/\*\*/g, "");
  const lines = t.split("\n").map((line) => {
    const plain = line.replace(/^\s*(?:>\s*)*/, "");
    if (/^\s*(?:[-*_]\s*){3,}$/.test(plain)) return "";
    const said = plain.replace(/^#{1,6}\s+/, "").replace(/^[-*+]\s+(?:\[[ xX]\]\s+)?/, "").trim();
    // Headings and list items have no full stop, and would run into the next line.
    return /[\p{L}\p{N}\u0000)"'”’]$/u.test(said) ? `${said}.` : said;
  });
  return lines
    .filter(Boolean)
    .join("\n")
    .replace(/\u0000(\d+)\u0000/g, (_, i: string) => code[Number(i)]);
}

/** A piece shorter than this is said together with the next one. */
const SHORT = 24;

/**
 * A reply as sentences to say one by one. While it is still being written the
 * last one is left out, so what was handed out never changes afterwards.
 */
export function inSentences(markdown: string, writing = false): string[] {
  // Lines with a bar can still turn out to be a table.
  const sure = writing ? markdown.replace(/(?:^|\n)(?:[^\n]*\|[^\n]*\n?)+$/, "\n") : markdown;
  const out: string[] = [];
  for (const line of plainWords(sure).split("\n")) {
    let held = "";
    // The first few words go out at once: silence is worse than a short start.
    const enough = () => (out.length ? held.trim().length >= SHORT : /\p{L}{2}/u.test(held));
    for (const part of line.match(/.+?[.!?…]+["'”’)]*(?=\s|$)|.+$/g) ?? []) {
      held += part;
      if (!enough()) continue;
      out.push(held.trim());
      held = "";
    }
    if (held.trim()) out.push(held.trim());
  }
  const said = out.filter((s) => /[\p{L}\p{N}]/u.test(s));
  return writing ? said.slice(0, -1) : said;
}

function firstClause(plain: string): string | null {
  const text = plain.replace(/\s+/g, " ").trim();
  const match = text.match(/^(.{12,}?[,;:])(?:\s+|$)/);
  if (!match) return null;
  const clause = match[1].trim();
  return /\p{L}{2}/u.test(clause) ? clause : null;
}

/** Keep a clause already spoken as the first piece when the sentence finishes. */
function withClause(parts: string[], plain: string): string[] {
  const clause = firstClause(plain);
  if (!parts.length) return clause ? [clause] : [];
  if (!clause || parts[0] === clause || !parts[0].startsWith(clause)) return parts;
  const rest = parts[0].slice(clause.length).trim();
  return rest ? [clause, rest, ...parts.slice(1)] : parts;
}

/**
 * What Talk can say while a reply is still being written. A finished first
 * sentence goes out at once, and a first clause if no sentence is ready yet.
 * `inSentences` stays unchanged: it still holds the last piece while writing.
 */
export function spokenLead(markdown: string, writing = false): string[] {
  if (!writing) return withClause(inSentences(markdown, false), plainWords(markdown));
  const sure = markdown.replace(/(?:^|\n)(?:[^\n]*\|[^\n]*\n?)+$/, "\n");
  const plain = plainWords(sure);
  const all = inSentences(sure, false);
  // plainWords adds a stop to a line that has none, so look at the raw reply.
  const finished = /[.!?…]["'”’)]*\s*$/.test(sure.trim());
  const ready = finished ? all : all.slice(0, -1);
  return withClause(ready, plain);
}
