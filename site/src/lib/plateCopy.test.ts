import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { FIELD_GUIDE, PLATE_SPECIMENS, REAL_FEATURE_PHRASES } from "./plateCopy";

const here = dirname(fileURLToPath(import.meta.url));
const site = join(here, "../..");
const root = join(site, "..");

function corpus() {
  return [
    readFileSync(join(site, "src/components/Features.tsx"), "utf8"),
    readFileSync(join(site, "src/components/Hero.tsx"), "utf8"),
    readFileSync(join(site, "src/components/Promises.tsx"), "utf8"),
    readFileSync(join(site, "src/app/page.tsx"), "utf8"),
    readFileSync(join(site, "src/content/docs/assistants.mdx"), "utf8"),
    readFileSync(join(site, "README.md"), "utf8"),
    readFileSync(join(root, "README.md"), "utf8"),
    readFileSync(join(root, "src/art/AssistantBird.tsx"), "utf8"),
    readFileSync(join(root, "src/assistants-fixture.ts"), "utf8"),
    readFileSync(join(root, "docs/plan-assistants.md"), "utf8"),
  ].join("\n");
}

describe("plate and field-guide copy", () => {
  it("names only real Outrein capabilities", () => {
    const text = corpus().toLowerCase();
    for (const phrase of REAL_FEATURE_PHRASES) {
      expect(text, phrase).toContain(phrase.toLowerCase());
    }
    for (const specimen of PLATE_SPECIMENS) {
      expect(text).toContain(specimen.caption.toLowerCase());
    }
    for (const entry of FIELD_GUIDE) {
      expect(text).toContain(entry.title.toLowerCase());
    }
  });

  it("covers the four assistant looks", () => {
    expect(FIELD_GUIDE.map((e) => e.look)).toEqual(["reader", "lens", "glasses", "garden"]);
    expect(FIELD_GUIDE.map((e) => e.scene)).toEqual(["journal", "lab", "search", "memory"]);
  });

  it("keeps the approved home-page lines", () => {
    const hero = readFileSync(join(site, "src/components/Hero.tsx"), "utf8");
    const promises = readFileSync(join(site, "src/components/Promises.tsx"), "utf8");
    const home = readFileSync(join(site, "src/app/page.tsx"), "utf8");
    expect(hero).toContain("Private. Free. Gets smarter.");
    expect(hero).toContain("Download for Mac");
    expect(hero).toContain(
      "Outrein is a free Mac app for local models, with the harness in view. It runs on your Mac, with no account. Overnight it learns from your work, and you decide what it keeps.",
    );
    expect(hero).toContain("macOS 13 or later · Free and MIT licensed · No account");
    expect(hero).toContain("On an M4 Pro, the first-run model, Qwen3.5 4B, passed 60 of 60 first-hour tasks.");
    expect(hero).not.toContain("GitHub");
    expect(PLATE_SPECIMENS).toHaveLength(5);
    expect(PLATE_SPECIMENS.map((s) => s.caption)).toEqual(["Memory", "Tools", "Assistants", "Dreaming", "Adaptive harness"]);
    expect(PLATE_SPECIMENS.find((s) => s.caption === "Dreaming")?.note).toBe(
      "Overnight it learns from your work, and you decide what it keeps.",
    );
    expect(home).toContain(
      "A free Mac app for local models, for people who want the work to stay on this Mac, with no account, and with a harness that learns from how the model behaves here.",
    );
    expect(promises).toContain('title: "Runs on your Mac."');
    expect(promises).toContain('title: "Open source, no account."');
    expect(promises).toContain('title: "You decide what it keeps."');
    expect(promises).toContain(
      "Outrein is MIT licensed and runs open-weight, open-source models. The source is on GitHub. Download the disk image or install with Homebrew. There is no Outrein cloud model and no sign-in. You bring a Mac and a model that fits.",
    );
    expect(FIELD_GUIDE.map((e) => e.body)).toEqual([
      "Wren edits writing and keeps your voice.",
      "Rook reviews code and looks for what breaks.",
      "Scout looks things up and shows the source.",
      "Memory lists every saved fact, so you can search, edit, pin, forget, and scope it.",
    ]);
  });
});
