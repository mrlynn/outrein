import { isTauri } from "@tauri-apps/api/core";
import { cancel, checkPermissions, Format, requestPermissions, scan } from "@tauri-apps/plugin-barcode-scanner";

const root = document.documentElement;

/** The person, or a rule on this phone, keeps the camera off for Outrein. */
export const NO_CAMERA = "no camera";

/**
 * Reads the code on the Mac's screen. The camera sits behind the page, which
 * turns clear meanwhile (`data-scanning` in mobile.css). Null when the person
 * stopped it. Throws when it may not use the camera.
 */
export async function readCode(): Promise<string | null> {
  if (!isTauri()) return null;
  let may = await checkPermissions();
  if (may !== "granted") may = await requestPermissions();
  if (may !== "granted") throw new Error(NO_CAMERA);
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
