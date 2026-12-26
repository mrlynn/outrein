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
});
