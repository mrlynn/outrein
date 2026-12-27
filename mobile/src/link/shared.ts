/** What the share sheet left for Pip. The same as `Shared` in mobile/src-tauri/src/shared.rs. */
export interface Shared {
  id: string;
  /** What the person wants done with it. */
  note: string;
  title: string;
  link: string;
  text: string;
  /** Photos and files, which wait in the bag under these ids. */
  files?: { id: string; name: string; picture: boolean }[];
}

/** As the person would have written it themselves: what they want, then what it is about. */
export function inWords({ note, title, link, text, files }: Shared) {
  // The title of a photo or file is only its name, which it has already.
  const about = [!files?.length && title !== text && title !== link ? title : "", link].filter(Boolean).join("\n");
  const quote = text.trim() && text.trim() !== link ? text.trim().split("\n").map((l) => `> ${l}`.trimEnd()).join("\n") : "";
  return [note.trim(), about, quote].filter(Boolean).join("\n\n");
}
