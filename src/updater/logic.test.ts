import { describe, expect, it } from "vitest";
import {
  compareVersions,
  friendlyError,
  indicatorLabel,
  isNewer,
  parseManifest,
  pubkeyConfigured,
  restartBlock,
  settingEnabled,
} from "./logic";

const MANIFEST = `{
  "version": "0.4.0",
  "notes": "Fixes.",
  "pub_date": "2026-12-22T12:00:00Z",
  "platforms": {
    "darwin-aarch64": { "signature": "sig", "url": "https://example.test/Outrein.app.tar.gz" },
    "darwin-x86_64": { "signature": "sig", "url": "https://example.test/Outrein.app.tar.gz" }
  }
}`;

describe("updater logic", () => {
  it("treats empty settings as on", () => {
    expect(settingEnabled("")).toBe(true);
    expect(settingEnabled("on")).toBe(true);
    expect(settingEnabled("off")).toBe(false);
  });

  it("compares versions and ignores a leading v", () => {
    expect(isNewer("0.3.0", "0.4.0")).toBe(true);
    expect(isNewer("v0.3.0", "0.3.1")).toBe(true);
    expect(isNewer("0.4.0", "0.4.0")).toBe(false);
    expect(isNewer("0.4.0", "0.3.9")).toBe(false);
    expect(compareVersions("1.0", "1.0.0")).toBe(0);
    expect(compareVersions("0.10.0", "0.9.0")).toBe(1);
  });

  it("reads a manifest that covers both Mac architectures", () => {
    const manifest = parseManifest(MANIFEST);
    expect(manifest.version).toBe("0.4.0");
    expect(manifest.platforms["darwin-aarch64"].url).toBe(manifest.platforms["darwin-x86_64"].url);
    expect(() =>
      parseManifest(`{"version":"0.4.0","platforms":{"darwin-aarch64":{"signature":"s","url":"https://x"}}}`),
    ).toThrow(/darwin-x86_64/);
  });

  it("defers restart while work is in progress", () => {
    expect(restartBlock({ agent: false, download: false, ratchet: false })).toBeNull();
    expect(restartBlock({ agent: true, download: false, ratchet: false })).toMatch(/reply/);
    expect(restartBlock({ agent: false, download: true, ratchet: false })).toMatch(/downloading/);
    expect(restartBlock({ agent: false, download: false, ratchet: true })).toMatch(/Ratchet/);
  });

  it("turns updater failures into plain messages", () => {
    expect(friendlyError("signature mismatch")).toMatch(/verified/);
    expect(friendlyError("os error 13 Permission denied")).toMatch(/Applications/);
    expect(friendlyError("error sending request for url")).toMatch(/internet/);
    expect(friendlyError("404 Not Found")).toMatch(/published/);
    expect(pubkeyConfigured("REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY")).toBe(false);
    expect(
      pubkeyConfigured(
        "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDVDRDg0MTQ5REVGRDVFQjcKUldTM1h2M2VTVUhZWE44WnRxSjNyTHdzMW1PeFhTMXFSL0V5SHdzNFR1RDdvQnErUC9kOG9yVlQK",
      ),
    ).toBe(true);
    expect(indicatorLabel("ready", true)).toBe("Update ready");
    expect(indicatorLabel("available", false)).toBe("Update available");
    expect(indicatorLabel("upToDate", false)).toBeNull();
  });
});
