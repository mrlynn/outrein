/**
 * The window keeps some choices in localStorage, outside the data folder: the
 * appearance, the last model, whether the first run is over. They travel with
 * a backup, and change together with the data when it is switched.
 */
import { api } from "../api";

/** About this Mac's downloads, so it stays out. */
const NOT_KEPT = ["outrein.unfinishedDownload"];

export function snapshotInterface(): Record<string, string> {
  const out: Record<string, string> = {};
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i);
    if (key && !NOT_KEPT.includes(key)) out[key] = localStorage.getItem(key) ?? "";
  }
  return out;
}

/**
 * Takes over what belongs to the data, when that has just changed. True means
 * the page must load again, because parts of it have already read the old values.
 */
export async function takeInterface(io: Pick<typeof api, "dataInterface" | "dataInterfaceDone"> = api): Promise<boolean> {
  try {
    const next = await io.dataInterface();
    if (!next) return false;
    localStorage.clear();
    for (const [key, value] of Object.entries(next)) if (typeof value === "string") localStorage.setItem(key, value);
    await io.dataInterfaceDone();
    return true;
  } catch {
    // The file stays, so the next start tries again.
    return false;
  }
}
