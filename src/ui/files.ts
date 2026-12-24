/** File attachments for the composer: PDFs, text and code. Images go through ./images. */

import { api, type Attachment } from "../api";
import { readAsDataUrl } from "./images";

export const MAX_FILES = 10;
export const MAX_FILE_BYTES = 32 * 1024 * 1024;

/** Every file in a paste or a drop. */
export function droppedFiles(list: DataTransfer | null): File[] {
  if (!list) return [];
  const fromItems = Array.from(list.items ?? [])
    .filter((item) => item.kind === "file")
    .map((item) => item.getAsFile())
    .filter((file): file is File => !!file);
  return fromItems.length ? fromItems : Array.from(list.files ?? []);
}

export function isImage(file: Pick<File, "type">): boolean {
  return file.type.startsWith("image/") && file.type !== "image/svg+xml";
}

/** A rough token count: about four characters a token for English and code. */
export function estimateTokens(text: string): number {
  return Math.ceil(text.length / 4);
}

export function formatTokens(n: number): string {
  if (n < 1000) return `${n} tokens`;
  return `${n < 10_000 ? (n / 1000).toFixed(1) : Math.round(n / 1000)}k tokens`;
}

/** What a chip says under the file's name. */
export function fileDetail(a: Pick<Attachment, "kind" | "pages" | "text" | "truncated">): string {
  const parts: string[] = [];
  if (a.kind === "pdf") parts.push(a.pages === 1 ? "PDF, 1 page" : `PDF, ${a.pages ?? "?"} pages`);
  else parts.push(a.kind === "folder" ? "Folder" : a.kind === "recipe" ? "Recipe" : "Text");
  parts.push(`~${formatTokens(estimateTokens(a.text))}`);
  if (a.truncated) parts.push("cut short");
  return parts.join(" · ");
}

export type ReadFile = (name: string, data: string) => Promise<Attachment>;

/** Reads files and adds them to the list, keeping the cap. Returns the new list and any problems. */
export async function addFiles(
  current: Attachment[],
  files: File[],
  read: ReadFile = api.readAttachment,
): Promise<{ files: Attachment[]; problems: string[] }> {
  const problems: string[] = [];
  const out = [...current];
  for (const file of files) {
    if (out.length >= MAX_FILES) {
      problems.push(`A message can carry at most ${MAX_FILES} files.`);
      break;
    }
    if (file.size > MAX_FILE_BYTES) {
      problems.push(`${file.name} is over 32 MB.`);
      continue;
    }
    if (out.some((a) => a.name === file.name && a.size === file.size)) continue;
    try {
      out.push(await read(file.name, await readAsDataUrl(file)));
    } catch (e) {
      problems.push(String(e).replace(/^Error: /, ""));
    }
  }
  return { files: out, problems };
}
