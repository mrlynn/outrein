/** Pure update helpers: versions, the latest.json shape, busy restarts, and plain errors. */

export interface PlatformAsset {
  signature: string;
  url: string;
}

export interface LatestManifest {
  version: string;
  notes: string;
  pubDate: string;
  platforms: Record<string, PlatformAsset>;
}

export interface BusyState {
  agent: boolean;
  download: boolean;
  ratchet: boolean;
}

export type CheckStatus = "upToDate" | "available" | "ready" | "error" | "unavailable";

export interface CheckResult {
  status: CheckStatus | string;
  currentVersion: string;
  version: string | null;
  notes: string | null;
  downloaded: boolean;
  message: string | null;
}

const PLACEHOLDER = "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY";

export function settingEnabled(value: string | null | undefined): boolean {
  const v = (value ?? "").trim();
  return v !== "off" && v !== "false" && v !== "0";
}

export function pubkeyConfigured(pubkey: string): boolean {
  const key = pubkey.trim();
  return key.length > 0 && key !== PLACEHOLDER && !key.startsWith("REPLACE_");
}

function parts(version: string): number[] {
  return version
    .trim()
    .replace(/^[vV]/, "")
    .split(/[.+-]/)
    .map((p) => p.match(/^\d+/)?.[0] ?? "")
    .filter(Boolean)
    .map((p) => Number(p));
}

export function compareVersions(a: string, b: string): number {
  const left = parts(a);
  const right = parts(b);
  const n = Math.max(left.length, right.length);
  for (let i = 0; i < n; i++) {
    const d = (left[i] ?? 0) - (right[i] ?? 0);
    if (d !== 0) return d < 0 ? -1 : 1;
  }
  return 0;
}

export function isNewer(current: string, latest: string): boolean {
  return compareVersions(latest, current) > 0;
}

export function parseManifest(json: string): LatestManifest {
  let raw: unknown;
  try {
    raw = JSON.parse(json);
  } catch {
    throw new Error("The update list could not be read.");
  }
  if (!raw || typeof raw !== "object") {
    throw new Error("The update list could not be read.");
  }
  const obj = raw as Record<string, unknown>;
  const version = String(obj.version ?? "").trim();
  if (!version) throw new Error("The update list has no version.");
  const platforms = (obj.platforms ?? {}) as Record<string, PlatformAsset>;
  for (const key of ["darwin-aarch64", "darwin-x86_64"]) {
    const asset = platforms[key];
    if (!asset?.url?.trim() || !asset?.signature?.trim()) {
      throw new Error(`The update list has no ${key} download.`);
    }
  }
  return {
    version,
    notes: String(obj.notes ?? ""),
    pubDate: String(obj.pub_date ?? obj.pubDate ?? ""),
    platforms,
  };
}

export function restartBlock(busy: BusyState): string | null {
  if (busy.agent) return "Outrein is still working on a reply. Restart when it finishes.";
  if (busy.download) return "A model is still downloading. Restart when it finishes.";
  if (busy.ratchet) return "A Ratchet run is still going. Restart when it finishes.";
  return null;
}

export function friendlyError(raw: string): string {
  const lower = raw.toLowerCase();
  if (lower.includes("placeholder") || (lower.includes("public key") && lower.includes("replace"))) {
    return "This copy of Outrein isn't set up to update itself.";
  }
  if (lower.includes("sign") || lower.includes("minisign") || lower.includes("signature") || lower.includes("checksum")) {
    return "This update couldn't be verified, so it wasn't installed.";
  }
  if (
    lower.includes("permission") ||
    lower.includes("os error 13") ||
    lower.includes("read-only") ||
    lower.includes("readonly") ||
    lower.includes("operation not permitted")
  ) {
    return "Outrein couldn't replace the app. Move Outrein to Applications, or install the new version from the disk image.";
  }
  if (lower.includes("404") || lower.includes("not found")) {
    return "No published update is available yet.";
  }
  if (
    lower.includes("timed out") ||
    lower.includes("timeout") ||
    lower.includes("dns") ||
    lower.includes("connect") ||
    lower.includes("network") ||
    lower.includes("offline") ||
    lower.includes("error sending request")
  ) {
    return "Outrein couldn't reach the update server. Check the internet connection and try again.";
  }
  return "Outrein couldn't check for updates. Try again in a little while.";
}

export function indicatorLabel(status: string, downloaded: boolean): string | null {
  if (status === "ready" || downloaded) return "Update ready";
  if (status === "available") return "Update available";
  return null;
}
