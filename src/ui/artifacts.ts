import type { Message } from "../api";

/** Something the artifacts panel shows: a file in the chat's folder, or a code block from a reply. */
export interface ArtifactRef {
  /** The file's path as the model wrote it. Absent for a code block. */
  path?: string;
  /** A code block's text. Absent for a file. */
  code?: string;
  /** A code block's language, from its fence. */
  lang?: string;
  /** What the header shows. */
  title: string;
}

export interface ArtifactVersion {
  content: string;
  /** How this version came about, for the version picker's tooltip. */
  source: "write" | "edit" | "disk" | "reply";
}

export type ArtifactKind = "html" | "svg" | "markdown" | "code";

const EXT_LANG: Record<string, string> = {
  htm: "html",
  md: "markdown",
  markdown: "markdown",
  mjs: "js",
  cjs: "js",
  yml: "yaml",
};

/** The language to highlight with: the fence's, or the file extension's. */
export function langOf(ref: Pick<ArtifactRef, "path" | "lang">): string | undefined {
  if (ref.lang) return ref.lang.toLowerCase();
  const ext = /\.([a-z0-9]+)$/i.exec(ref.path ?? "")?.[1]?.toLowerCase();
  return ext ? (EXT_LANG[ext] ?? ext) : undefined;
}

/** What Preview can draw. Anything else only has Code. */
export function kindOf(ref: Pick<ArtifactRef, "path" | "lang">, content = ""): ArtifactKind {
  const lang = langOf(ref);
  if (lang === "html") return "html";
  if (lang === "svg" || (lang === "xml" && /^\s*(<\?xml[^>]*>\s*)?<svg[\s>]/i.test(content))) return "svg";
  if (lang === "markdown" || lang === "md") return "markdown";
  return "code";
}

/** True for files worth opening in the panel: text the app can show, not images or binaries. */
export function isPanelFile(path: string): boolean {
  return !/\.(png|jpe?g|gif|webp|heic|ico|pdf|zip|gz|tar|dmg|bin|exe|so|dylib|wasm|mp3|mp4|mov|wav)$/i.test(path);
}

/** A code block in a reply is worth a panel when it is long or is something Preview can draw. */
export function worthAPanel(code: string, lang?: string): boolean {
  const l = lang?.toLowerCase();
  if (l === "mermaid") return false;
  if (l === "html" || l === "svg" || (l === "xml" && code.includes("<svg"))) return code.length > 40;
  return code.split("\n").length >= 15;
}

const norm = (p: string) => p.trim().replace(/^\.\//, "").replace(/\/+$/, "");

/** True when two paths the model wrote name the same file (one may be absolute). */
export function samePath(a: string, b: string): boolean {
  const x = norm(a);
  const y = norm(b);
  if (x === y) return true;
  if (x.startsWith("/") === y.startsWith("/")) return false;
  const [abs, rel] = x.startsWith("/") ? [x, y] : [y, x];
  return abs.endsWith(`/${rel}`);
}

/**
 * Every version of a file the chat's tool calls made, oldest first: each
 * write_file's content, and each search_replace applied to the version
 * before it. Failed and staged calls are skipped. An edit with no earlier
 * version to apply to (the file was there before the chat) is skipped too.
 */
export function fileVersions(messages: Message[], path: string): ArtifactVersion[] {
  const results = new Map<string, Message>();
  for (const m of messages) if (m.role === "tool" && m.toolCallId) results.set(m.toolCallId, m);
  const out: ArtifactVersion[] = [];
  for (const m of messages) {
    if (m.role !== "assistant" || !m.toolCalls) continue;
    for (const call of m.toolCalls) {
      const a = call.arguments as Record<string, unknown>;
      if (typeof a.path !== "string" || !samePath(a.path, path)) continue;
      const result = results.get(call.id);
      if (!result?.toolOk) continue;
      if (call.name === "write_file" && typeof a.content === "string" && result.content.startsWith("Wrote ")) {
        out.push({ content: a.content, source: "write" });
      } else if (
        call.name === "search_replace" &&
        typeof a.old_string === "string" &&
        typeof a.new_string === "string" &&
        out.length
      ) {
        const prev = out[out.length - 1].content;
        const at = prev.indexOf(a.old_string);
        if (at < 0) continue;
        out.push({ content: prev.slice(0, at) + a.new_string + prev.slice(at + a.old_string.length), source: "edit" });
      }
    }
  }
  return out;
}

/** Adds what is on disk now as the last version when it differs from the last one the chat made. */
export function withDisk(versions: ArtifactVersion[], disk: string | null): ArtifactVersion[] {
  if (disk === null) return versions;
  const last = versions[versions.length - 1];
  if (last && last.content === disk) return versions;
  return [...versions, { content: disk, source: "disk" }];
}

const CSP =
  "default-src 'none'; script-src 'unsafe-inline' https:; style-src 'unsafe-inline' https:; " +
  "img-src data: blob: https:; font-src data: https:; media-src data: blob: https:; connect-src 'none'; frame-src 'none'; form-action 'none'";

/**
 * HTML for the Preview iframe, with a Content-Security-Policy that keeps the
 * page from calling out (no fetch, no forms, no frames). Scripts and styles
 * may still load from https so pages that use a CDN library still draw.
 */
export function sandboxHtml(html: string): string {
  const meta = `<meta http-equiv="Content-Security-Policy" content="${CSP}">`;
  const head = /<head(\s[^>]*)?>/i.exec(html);
  if (head) return html.slice(0, head.index + head[0].length) + meta + html.slice(head.index + head[0].length);
  const open = /<html(\s[^>]*)?>/i.exec(html);
  if (open) return html.slice(0, open.index + open[0].length) + `<head>${meta}</head>` + html.slice(open.index + open[0].length);
  const doctype = /^\s*<!doctype[^>]*>/i.exec(html);
  if (doctype) return doctype[0] + meta + html.slice(doctype[0].length);
  return meta + html;
}

/** The name the header shows for a file. */
export function baseName(path: string): string {
  return norm(path).split("/").pop() || path;
}
