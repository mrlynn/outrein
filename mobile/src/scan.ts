import { isTauri } from "@tauri-apps/api/core";
import { cancel, checkPermissions, Format, requestPermissions, scan } from "@tauri-apps/plugin-barcode-scanner";

const root = document.documentElement;

/**
 * Reads the code on the Mac's screen. The camera sits behind the page, which
 * turns clear meanwhile (`data-scanning` in mobile.css). Null when the person
 * stopped it or there is no camera to look through.
 */
export async function readCode(): Promise<string | null> {
  if (!isTauri()) return null;
  let may = await checkPermissions();
  if (may !== "granted") may = await requestPermissions();
  if (may !== "granted") return null;
  root.toggleAttribute("data-scanning", true);
  try {
    return (await scan({ windowed: true, formats: [Format.QRCode] })).content;
  } catch {
    return null;
  } finally {
    root.toggleAttribute("data-scanning", false);
  }
}

export function stopReading() {
  root.toggleAttribute("data-scanning", false);
  if (isTauri()) void cancel().catch(() => {});
}
