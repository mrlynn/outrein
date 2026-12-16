import { readFileSync } from "node:fs";
import { join } from "node:path";
import GithubSlugger from "github-slugger";
import { DOC_PAGES, GLOSSARY_PAGE, docHref } from "@/lib/docs";
import { GLOSSARY, plainDefinition } from "@/content/glossary";
import type { SearchEntry } from "@/lib/searchIndex";

// Built once, at build time, from the MDX sources and the glossary.
export const dynamic = "force-static";

const DIR = join(process.cwd(), "src", "content", "docs");

/** Markdown and MDX down to the words a reader sees. */
function plain(md: string): string {
  return md
    .replace(/^```.*$/gm, "")
    .replace(/<[A-Z]\w*[^>]*\/>/g, " ") // <Figure … />
    .replace(/<\/?[A-Za-z]\w*[^>]*>/g, " ") // <Callout …>, </Callout>
    .replace(/!\[[^\]]*\]\([^)]*\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/[*_`>|]/g, " ")
    .replace(/^\s*[-:]+\s*$/gm, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function headingText(raw: string): string {
  return raw.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/[*_`]/g, "").trim();
}

function pageEntries(slug: string, title: string, description: string): SearchEntry[] {
  const src = readFileSync(join(DIR, `${slug}.mdx`), "utf8").replace(/^(import|export) .*$/gm, "");
  const slugger = new GithubSlugger();
  const out: SearchEntry[] = [];
  // Keep "## " lines out of code blocks in the MDX: they would read as headings here.
  const parts = src.split(/^(#{2,4}) (.+)$/m);
  // parts: [intro, hashes, heading, body, hashes, heading, body, …]
  out.push({ kind: "page", title, page: title, href: docHref(slug), text: `${description} ${plain(parts[0])}`.slice(0, 600) });
  for (let i = 1; i < parts.length; i += 3) {
    const heading = headingText(parts[i + 1]);
    const id = slugger.slug(heading);
    const body = parts[i + 2] ?? "";
    out.push({ kind: "section", title: heading, page: title, href: `${docHref(slug)}#${id}`, text: plain(body).slice(0, 600) });
  }
  return out;
}

export function GET() {
  const entries: SearchEntry[] = [];
  for (const p of DOC_PAGES) entries.push(...pageEntries(p.slug, p.title, p.description));
  entries.push({ kind: "page", title: GLOSSARY_PAGE.title, page: GLOSSARY_PAGE.title, href: docHref(GLOSSARY_PAGE.slug), text: GLOSSARY_PAGE.description });
  for (const t of GLOSSARY) {
    entries.push({ kind: "term", title: t.term, page: GLOSSARY_PAGE.title, href: `${docHref(GLOSSARY_PAGE.slug)}#${t.id}`, text: `${t.aka ? t.aka.join(", ") + ". " : ""}${plainDefinition(t.definition)}` });
  }
  return Response.json(entries);
}
