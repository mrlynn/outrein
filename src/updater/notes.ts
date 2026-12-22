/** Safe hrefs for release notes shown in the update sheet. */

const SAFE = /^(https?:|mailto:)/i;

/** An http(s) or mail link the sheet may open, or null if it should stay text. */
export function safeNotesHref(href: string | null | undefined): string | null {
  if (!href) return null;
  const trimmed = href.trim();
  if (!SAFE.test(trimmed)) return null;
  try {
    const url = new URL(trimmed);
    if (!SAFE.test(url.protocol)) return null;
    return url.href;
  } catch {
    return null;
  }
}
