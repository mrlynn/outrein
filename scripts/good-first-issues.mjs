#!/usr/bin/env node
/**
 * Print `gh issue create` commands for the starter issues in
 * docs/community/good-first-issues.md. Does not call GitHub.
 *
 *   node scripts/good-first-issues.mjs
 */
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const repo = "mrlynn/outrein";

const issues = [
  {
    title: "Add a site docs page for Activity",
    labels: ["good first issue", "documentation"],
    body: `Activity is in the app (docs/activity.md, src/components/ActivityView.tsx) but site/src/lib/docs.ts has no Activity page.

Add site/src/content/docs/activity.mdx, register it in site/src/lib/docs.ts and site/src/app/docs/[slug]/page.tsx, and match docs/activity.md, including the current limits (Lab, bake-off, and Ollama downloads have no Stop yet).

Done when /docs/activity builds and appears in the docs sidebar.`,
  },
  {
    title: "Add a site docs page for Auto",
    labels: ["good first issue", "documentation"],
    body: `docs/auto.md describes Auto: Pip picks a model on this Mac. The site never documents that picker.

Add site/src/content/docs/auto.mdx from docs/auto.md and register it. State that Auto stays on this Mac, leaves remote servers alone unless allowed, and never picks Ollama cloud models.

Done when /docs/auto builds.`,
  },
  {
    title: "Document backup on the site",
    labels: ["good first issue", "documentation"],
    body: `docs/backup.md covers .outreinbackup, restore, and Start fresh. site/src/content/docs/settings-and-privacy.mdx does not mention Your data.

Add a Your data section or a backup docs page. Say models and saved keys stay out, the file is not encrypted, and restore sets old data aside instead of deleting it.

Done when a reader of the site docs can find backup without opening the GitHub docs/ folder.`,
  },
  {
    title: "Add missing commands to the site CLI table",
    labels: ["good first issue", "documentation"],
    body: `site/src/content/docs/cli.mdx omits route, recipe, backup, and tui. docs/headless.md and docs/tui.md already describe them.

Add those four rows with one accurate sentence each.

Done when the site table matches the repo docs.`,
  },
  {
    title: "Glossary entries for Auto, Activity, and backup",
    labels: ["good first issue", "documentation"],
    body: `site/src/content/glossary.ts has running-now and recipe, but not Auto (the model picker), Activity, or backup.

Add three terms with stable ids. Auto must mean the model picker, not tool-calling Auto.

Done when the glossary page and search include the three terms.`,
  },
  {
    title: "Fix the stale opening of docs/headless.md",
    labels: ["good first issue", "documentation"],
    body: `docs/headless.md still says the first argument is run, probes, lab, card or list. The same file documents many more commands, and src-tauri/src/headless.rs lists the real names.

Rewrite the first paragraph to match the command table.

Done when the opening is no longer limited to those five commands.`,
  },
  {
    title: "Show dark recipe screenshots in the README",
    labels: ["good first issue", "documentation"],
    body: `The Recipes section of README.md only embeds light shots. Matching dark files already exist under docs/screenshots/recipes/.

Add each dark image the way Activity screenshots already do.

Done when every recipe screenshot in the README has a light and a dark file that exists on disk.`,
  },
  {
    title: "Mention the Auto model picker in the site chat docs",
    labels: ["good first issue", "documentation"],
    body: `site/src/content/docs/chat-and-agents.mdx tells people to pick a model with the model pill. It does not mention Auto (docs/auto.md).

Add a short paragraph: new chats start on Auto once two or more local chat models are available, and a model you pick yourself wins.

Done when the chat docs name Auto and link to the Auto page or docs/auto.md.`,
  },
  {
    title: "Add a site docs page for mentions",
    labels: ["good first issue", "documentation"],
    body: `docs/mentions.md documents typing @ for assistants, files, folders, project files, and recipes. The site chat docs do not cover it.

Add mentions.mdx, register it, and link it from Chat. A mentioned recipe does not start a guided run.

Done when /docs/mentions builds and matches docs/mentions.md.`,
  },
  {
    title: "Stop a Lab run from Running now",
    labels: ["good first issue"],
    body: `src-tauri/src/lib.rs starts Kind::Lab with activity::begin and never calls stop_with or stop_flag. src/components/LabView.tsx shows Running… and no Stop. Recall already uses stop_flag.

Add a cancel flag between trials, wire Activity Stop, and add a test that a cancelled Lab run is not saved as a finished success.

Done when Stop on Running now ends a Lab run.`,
  },
  {
    title: "Stop a bake-off from Running now",
    labels: ["good first issue"],
    body: `src-tauri/src/bakeoff.rs lists Kind::Bakeoff with no stop hook. src/components/BakeoffView.tsx has no Stop.

Cancel between models, wire Activity Stop, clean up temporary workspace copies, and add a test.

Done when Stop ends a bake-off.`,
  },
  {
    title: "Stop an Ollama pull from Running now",
    labels: ["good first issue"],
    body: `Built-in engine downloads call stop_with. pull_model in src-tauri/src/lib.rs lists Kind::Download with no stop. Ollama::pull in src-tauri/src/ollama.rs has no cancel flag.

Abort the pull when a flag is set, wire Activity Stop, and test against the fake Ollama server. No network.

Done when Stop cancels an Ollama pull and a partial download is not shown as a finished model.`,
  },
  {
    title: "Stop a probe suite from Running now",
    labels: ["good first issue"],
    body: `Probe runs list Kind::Probes without stop_flag. src/components/TestView.tsx has no Stop. Recall and prove already cancel.

Add a cancel flag between probes, wire Activity Stop, and keep a cancelled suite from being saved as a complete scorecard.

Done when Stop ends a probe run and a test covers cancel.`,
  },
];

function shQuote(value) {
  return `'${String(value).replace(/'/g, `'\\''`)}'`;
}

console.log(`# Repo root: ${root}`);
console.log(`# These commands are printed only. Review them, then run the ones you want.\n`);

for (const issue of issues) {
  const labels = issue.labels.map((label) => `--label ${shQuote(label)}`).join(" ");
  console.log(
    `gh issue create --repo ${repo} --title ${shQuote(issue.title)} ${labels} --body ${shQuote(issue.body)}`,
  );
  console.log("");
}
