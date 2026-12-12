import { isTauri } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api, type TranscriptOptions } from "../api";

/** Asks where to save a chat's Markdown, then writes it. Returns the path, or null if cancelled. */
export async function saveTranscript(conversationId: string, options?: TranscriptOptions): Promise<string | null> {
  const transcript = await api.exportTranscript(conversationId, options);
  const bytes = Array.from(new TextEncoder().encode(transcript.markdown));
  if (isTauri()) {
    const path = await saveDialog({
      defaultPath: transcript.fileName,
      filters: [{ name: "Markdown", extensions: ["md"] }],
    });
    if (typeof path !== "string" || !path) return null;
    await api.writeExport(path, bytes);
    return path;
  }
  const url = URL.createObjectURL(new Blob([transcript.markdown], { type: "text/markdown" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = transcript.fileName;
  link.click();
  URL.revokeObjectURL(url);
  return transcript.fileName;
}

/** Copies a chat's Markdown to the clipboard. */
export async function copyTranscript(conversationId: string): Promise<void> {
  const transcript = await api.exportTranscript(conversationId);
  await navigator.clipboard.writeText(transcript.markdown);
}
