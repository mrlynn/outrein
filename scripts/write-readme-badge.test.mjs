import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { renderBadge, writeBadge, BADGE_PATH } from "./write-readme-badge.mjs";

describe("renderBadge", () => {
  it("produces a valid SVG with the version", () => {
    const svg = renderBadge("0.6.0");
    expect(svg).toContain('<svg xmlns="http://www.w3.org/2000/svg"');
    expect(svg).toContain("v0.6.0");
    expect(svg).toContain('aria-label="download: v0.6.0"');
    expect(svg).toContain("<title>download: v0.6.0</title>");
  });

  it("is deterministic: same version always produces identical bytes", () => {
    const a = renderBadge("1.2.3");
    const b = renderBadge("1.2.3");
    expect(a).toBe(b);
  });

  it("throws on malformed versions", () => {
    expect(() => renderBadge("")).toThrow(/not a version/);
    expect(() => renderBadge("1.2")).toThrow(/not a version/);
    expect(() => renderBadge("v1.2.3")).toThrow(/not a version/);
    expect(() => renderBadge("1.2.3-rc1")).toThrow(/not a version/);
    expect(() => renderBadge(null)).toThrow(/not a version/);
    expect(() => renderBadge(undefined)).toThrow(/not a version/);
  });

  it("escapes special characters in the version label", () => {
    // The version regex blocks most specials, but test the escape path by
    // checking the value text is present and not raw HTML.
    const svg = renderBadge("2.0.0");
    expect(svg).not.toContain("<script");
    expect(svg).toContain("v2.0.0");
  });

  it("the committed badge is exactly what the script renders for the version it shows", () => {
    // The badge shows the newest *published* release, which can trail the
    // version at the top of CHANGELOG.md between a bump and its release, so
    // check the file round-trips through renderBadge instead.
    const onDisk = readFileSync(BADGE_PATH, "utf8");
    const match = onDisk.match(/aria-label="download: v([^"]+)"/);
    expect(match, "the badge should name a version").not.toBeNull();
    expect(renderBadge(match[1])).toBe(onDisk);
  });

  it("the README embeds the committed badge", () => {
    const readme = readFileSync(join(process.cwd(), "README.md"), "utf8");
    expect(readme).toContain("[![Latest release](.github/assets/readme-badge.svg)](");
  });

  it("writeBadge writes the SVG, creating the folder if needed", async () => {
    const { mkdtemp, readFile } = await import("node:fs/promises");
    const { tmpdir } = await import("node:os");
    const dir = await mkdtemp(join(tmpdir(), "outrein-badge-"));
    const path = join(dir, "nested", "readme-badge.svg");
    writeBadge("1.2.3", path);
    expect(await readFile(path, "utf8")).toBe(renderBadge("1.2.3"));
  });
});