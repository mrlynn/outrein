import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const workflow = readFileSync(join(root, ".github/workflows/release.yml"), "utf8");
const updaterConf = JSON.parse(readFileSync(join(root, "src-tauri/tauri.updater.conf.json"), "utf8"));
const baseConf = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8"));
const releaseScript = readFileSync(join(root, "scripts/release.mjs"), "utf8");
const updaterDocs = readFileSync(join(root, "docs/updater.md"), "utf8");

/** Steps in release.yml, as `{ name, body }` blocks. */
function workflowSteps(yaml) {
  const parts = yaml.split(/\n(?=      - name: )/);
  return parts
    .filter((part) => part.startsWith("      - name: "))
    .map((body) => ({
      name: body.match(/^      - name: (.+)$/m)?.[1] ?? "",
      body,
    }));
}

function configEnablesUpdater(text) {
  if (/--config\s+src-tauri\/tauri\.updater\.conf\.json/.test(text)) {
    return updaterConf?.bundle?.createUpdaterArtifacts === true;
  }
  const inline = text.match(/--config\s+'(\{.*createUpdaterArtifacts.*\})'/);
  if (!inline) return false;
  try {
    return JSON.parse(inline[1])?.bundle?.createUpdaterArtifacts === true;
  } catch {
    return false;
  }
}

describe("release updater artifacts", () => {
  it("keeps createUpdaterArtifacts off in the default Tauri config", () => {
    expect(baseConf.bundle.createUpdaterArtifacts).toBe(false);
    expect(updaterConf.bundle.createUpdaterArtifacts).toBe(true);
  });

  it("does not rely on the unread TAURI_CONFIG environment variable", () => {
    expect(workflow).not.toMatch(/TAURI_CONFIG/);
    expect(releaseScript).not.toMatch(/TAURI_CONFIG/);
    expect(updaterDocs).not.toMatch(/TAURI_CONFIG/);
  });

  it("passes --config with createUpdaterArtifacts on every tauri build that can run with the updater key", () => {
    const builds = workflowSteps(workflow).filter((step) => /tauri build/.test(step.body));
    expect(builds.length).toBeGreaterThanOrEqual(2);
    for (const step of builds) {
      expect(step.body, step.name).toMatch(/HAS_UPDATER_KEY/);
      expect(configEnablesUpdater(step.body), step.name).toBe(true);
      expect(step.body, step.name).toMatch(/--config/);
    }
  });

  it("documents that the release build turns updater artifacts on with --config", () => {
    expect(updaterDocs).toMatch(/--config/);
    expect(updaterDocs).toMatch(/tauri\.updater\.conf\.json/);
    expect(updaterDocs).toMatch(/createUpdaterArtifacts/);
  });
});
