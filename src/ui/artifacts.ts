import type { Attachment, LibraryItem, Message } from "../api";
import { fileDetail } from "./files";
import { toDataUrl } from "./images";

/**
 * Something the files pane shows: a file in a chat's folder, a code block
 * from a reply, a file someone attached, or an image.
 */
export interface ArtifactRef {
  /** The file's path as the model wrote it. Absent for a code block. */
  path?: string;
  /** The chat whose folder holds `path`, when it is not the open chat (a project file). */
  chatId?: string;
  /** A code block's or an attached file's text. Absent for a file on disk. */
  code?: string;
  /** A code block's language, from its fence. */
  lang?: string;
  /** An image to show as it is, as a data URL (an attached image). */
  image?: string;
  /** What the header shows. */
  title: string;
}

export interface ArtifactVersion {
  content: string;
  /** How this version came about, for the version picker's tooltip. */
  source: "write" | "edit" | "disk" | "reply";
}

export type ArtifactKind = "html" | "svg" | "markdown" | "image" | "code";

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

const IMAGE_FILE = /\.(png|jpe?g|gif|webp|bmp|ico)$/i;

/** True for image files the pane draws as pictures. */
export function isImageFile(path: string): boolean {
  return IMAGE_FILE.test(path);
}

/** What Preview can draw. Anything else only has Code. */
export function kindOf(ref: Pick<ArtifactRef, "path" | "lang" | "image">, content = ""): ArtifactKind {
  if (ref.image || (ref.path && isImageFile(ref.path))) return "image";
  const lang = langOf(ref);
  if (lang === "html") return "html";
  if (lang === "svg" || (lang === "xml" && /^\s*(<\?xml[^>]*>\s*)?<svg[\s>]/i.test(content))) return "svg";
  if (lang === "markdown" || lang === "md") return "markdown";
  return "code";
}

/** An SVG as an image URL. Drawn as an image, scripts in it can't run. */
export function svgUrl(svg: string): string {
  // An image needs the namespace, which models leave out because inline SVG in HTML doesn't.
  const drawn = /<svg[^>]*\sxmlns=/i.test(svg) ? svg : svg.replace(/<svg(?=[\s>/])/i, '<svg xmlns="http://www.w3.org/2000/svg"');
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(drawn)}`;
}

/** True for files worth opening in the pane: text the app can show, or an image. Not binaries. */
export function isPanelFile(path: string): boolean {
  return !/\.(heic|pdf|zip|gz|tar|dmg|bin|exe|so|dylib|wasm|mp3|mp4|mov|wav)$/i.test(path);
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

/** One row in the files pane's list. */
export interface PaneFile {
  ref: ArtifactRef;
  /** Which list it sits in. */
  group: "chat" | "attached" | "project";
  /** The small line under the name. */
  detail: string;
  /** Picks the row's icon. */
  icon: "code" | "doc" | "image" | "web";
}

function iconFor(name: string, image = false): PaneFile["icon"] {
  if (image || isImageFile(name)) return "image";
  const lang = langOf({ path: name });
  if (lang === "html" || lang === "svg") return "web";
  if (lang === "markdown" || lang === "txt" || lang === "text" || lang === "pdf") return "doc";
  return "code";
}

const IMAGE_TOOLS = new Set(["image_generate", "image_edit", "transform_image"]);

/**
 * The files a chat touched, for the pane's list: what its tool calls wrote,
 * edited or saved (newest first, once each), then what the person attached.
 */
export function chatFiles(messages: Message[]): PaneFile[] {
  const results = new Map<string, Message>();
  for (const m of messages) if (m.role === "tool" && m.toolCallId) results.set(m.toolCallId, m);

  const made = new Map<string, { path: string; writes: number; edits: number; image: boolean; order: number }>();
  let order = 0;
  for (const m of messages) {
    if (m.role !== "assistant" || !m.toolCalls) continue;
    for (const call of m.toolCalls) {
      const result = results.get(call.id);
      if (!result?.toolOk) continue;
      const a = call.arguments as Record<string, unknown>;
      let path: string | null = null;
      let how: "write" | "edit" | "image" | null = null;
      if (call.name === "write_file" && typeof a.path === "string" && result.content.startsWith("Wrote ")) {
        path = a.path;
        how = "write";
      } else if (call.name === "search_replace" && typeof a.path === "string" && result.content.startsWith("Replaced ")) {
        path = a.path;
        how = "edit";
      } else if (IMAGE_TOOLS.has(call.name)) {
        const hit = /^Saved (\S+?\.(?:png|jpe?g|webp|gif))\b/i.exec(result.content);
        if (hit) {
          path = hit[1];
          how = "image";
        }
      }
      if (!path || !how) continue;
      const key = [...made.keys()].find((k) => samePath(k, path)) ?? norm(path);
      const entry = made.get(key) ?? { path, writes: 0, edits: 0, image: false, order: 0 };
      if (how === "edit") entry.edits++;
      else entry.writes++;
      entry.image ||= how === "image";
      entry.order = ++order;
      made.set(key, entry);
    }
  }

  const out: PaneFile[] = [...made.values()]
    .sort((x, y) => y.order - x.order)
    .map((f) => {
      const parts: string[] = [];
      if (f.image) parts.push("Image the chat saved");
      else if (f.writes && f.edits) parts.push(`Written, edited ${f.edits === 1 ? "once" : `${f.edits} times`}`);
      else if (f.edits) parts.push(f.edits === 1 ? "Edited once" : `Edited ${f.edits} times`);
      else parts.push(f.writes > 1 ? `Written ${f.writes} times` : "Written");
      const dir = norm(f.path).split("/").slice(0, -1).join("/");
      if (dir) parts.push(dir);
      return { ref: { path: f.path, title: baseName(f.path) }, group: "chat", detail: parts.join(" · "), icon: iconFor(f.path, f.image) };
    });

  let shot = 0;
  for (const m of messages) {
    if (m.role !== "user") continue;
    for (const a of m.attachments ?? []) {
      // A folder's map and a recipe aren't files to look at.
      if (a.kind === "folder" || a.kind === "recipe") continue;
      if (out.some((f) => f.group === "attached" && f.ref.title === a.name && f.ref.code === a.text)) continue;
      out.push(attachedFile(a));
    }
    for (const img of m.images ?? []) {
      shot++;
      out.push({ ref: { image: toDataUrl(img), title: `Image ${shot}` }, group: "attached", detail: "Attached image", icon: "image" });
    }
  }
  return out;
}

/** A file someone attached, shown from the text the app read out of it. */
export function attachedFile(a: Attachment, group: PaneFile["group"] = "attached"): PaneFile {
  const lang = a.kind === "pdf" ? "text" : langOf({ path: a.name });
  return { ref: { code: a.text, lang, title: a.name }, group, detail: fileDetail(a), icon: iconFor(a.kind === "pdf" ? "x.pdf" : a.name) };
}

/** The project's library as pane rows: files other chats made, then files added to the project. */
export function projectFiles(items: LibraryItem[], added: Attachment[], currentChat: string | null): PaneFile[] {
  const out: PaneFile[] = [];
  for (const i of items) {
    if ((i.kind !== "made" && i.kind !== "image") || !i.path || !i.chatId || i.chatId === currentChat) continue;
    out.push({
      ref: { path: i.path, chatId: i.chatId, title: i.name || baseName(i.path) },
      group: "project",
      detail: i.chatTitle ? `From “${i.chatTitle}”` : "From another chat",
      icon: iconFor(i.path, i.kind === "image"),
    });
  }
  for (const a of added) out.push({ ...attachedFile(a, "project"), detail: `Project file · ${fileDetail(a)}` });
  return out;
}

/** The same file twice in the list? Compares by what the row opens. */
export function sameRef(a: ArtifactRef, b: ArtifactRef): boolean {
  if (a.path || b.path) return !!a.path && !!b.path && (a.chatId ?? "") === (b.chatId ?? "") && samePath(a.path, b.path);
  if (a.image || b.image) return a.image === b.image;
  return a.title === b.title && a.code === b.code;
}
