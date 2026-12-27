/**
 * Takes the app screenshots the site and docs use, light and dark, from the app's
 * preview build (src/preview.tsx), and writes them to public/shots as WebP.
 *
 *   npx vite --port 5199                       (in the repo root)
 *   node site/scripts/docs/shots.cjs [view…]   (needs ffmpeg for WebP)
 *
 * Each view is loaded fresh with its own query string, because the preview reads
 * the hash only when the page loads. A view may be `name` or `name?query`, so
 * `modes?who=1` is saved as modes-who.
 *
 * The preview matches a new install: Lab and learning stay off. Views of Lab
 * screens pass `lab=1` so Model Lab is in Library for those shots only.
 */
const { chromium } = require("playwright");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const BASE = process.env.PREVIEW_URL ?? "http://localhost:5199";
const OUT = path.join(__dirname, "..", "..", "public", "shots");

/** Every shot the marketing page and the docs currently show, plus the new features. */
const VIEWS = [
  "welcome", "welcome-empty", "welcome-chat", "welcome-setup", "welcome-download",
  "home", "chat", "modes?who=1", "agent-run", "agent-stuck", "self-check", "handoff",
  "settings", "memory", "sleep-settings", "explore", "fingerprint", "lineage", "board",
  "lab-score", "releases", "quick-check", "plan", "slash", "remember", "goal-dialog",
  "hooks", "subagents", "computer-use", "computer-see", "computer-ask", "new-project",
  "project-desk", "project-wiki", "project-runs", "journal", "journal-logbook",
  "skills", "plugins", "plugin-market", "sleep", "go-to-sleep", "quick-ask",
  "runs", "runs-fork", "runs-read", "files", "folder-ask", "compare", "projects",
  "import", "import-preview", "import-done",
  "listen-live", "listen-notes",
  "recipes", "recipe-overview", "recipe-shared",
  "recipe-builder-filled", "recipe-import-preview",
  "running", "prove-setup", "prove-score", "job-scores",
  "cli-installed",
  "activity", "memory-view", "memory-dreams", "context-chip", "context-inspector",
  "auto", "auto-menu",
];

const SLOW = new Set([
  "welcome", "welcome-empty", "welcome-chat", "welcome-setup", "welcome-download",
  "sleep", "journal", "journal-logbook", "home", "listen-live", "running",
  "activity", "recipe-builder-filled",
]);

/** Lab screens: turn Lab on for these shots only. */
const LAB_VIEWS = new Set([
  "board", "lab-score", "compare", "runs", "runs-fork", "runs-read",
  "prove-setup", "prove-score",
]);

function parseView(raw) {
  const q = raw.indexOf("?");
  if (q === -1) return { name: raw, view: raw, extra: "" };
  const view = raw.slice(0, q);
  const extra = raw.slice(q + 1);
  const name = extra === "who=1" && view === "modes" ? "assistant-chat" : `${view}-${extra.replace(/[^a-z0-9]+/gi, "-")}`;
  return { name, view, extra };
}

(async () => {
  const views = (process.argv.length > 2 ? process.argv.slice(2) : VIEWS).map(parseView);
  fs.mkdirSync(OUT, { recursive: true });
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "oh-shots-"));
  const browser = await chromium.launch();
  for (const scheme of ["light", "dark"]) {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 5 / 3, colorScheme: scheme });
    const page = await ctx.newPage();
    for (const v of views) {
      const extra = v.extra ? `&${v.extra}` : "";
      // welcome-download leaves a paused card in localStorage; keep later shots clean.
      if (v.view !== "welcome-download") {
        await page.goto(`${BASE}/?preview=1`);
        await page.evaluate(() => {
          try {
            localStorage.removeItem("outrein.unfinishedDownload");
            localStorage.removeItem("outrein.libraryOpen");
          } catch {
            /* preview still works without storage */
          }
        });
      }
      const lab = LAB_VIEWS.has(v.view) ? "&lab=1" : "";
      await page.goto(`${BASE}/?preview=1&scheme=${scheme}&view=${v.view}${extra}${lab}#${v.view}`);
      await page.waitForTimeout(SLOW.has(v.view) ? 3000 : 1500);
      if (v.view !== "welcome-download") {
        // Exact name only. Project starters are "Dismiss <title>" and opening one leaves the screen.
        const dismiss = page.getByRole("button", { name: "Dismiss", exact: true });
        if (await dismiss.count()) await dismiss.first().click();
      }
      const png = path.join(tmp, `${v.name}-${scheme}.png`);
      await page.screenshot({ path: png });
      execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-i", png, "-c:v", "libwebp", "-quality", "78", path.join(OUT, `${v.name}-${scheme}.webp`)]);
      console.log(`${v.name}-${scheme}`);
    }
    await ctx.close();
  }
  await browser.close();
})();
