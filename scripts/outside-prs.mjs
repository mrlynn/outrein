#!/usr/bin/env node
/**
 * The safety check for pull requests from outside. It says which ones a person
 * has to read before they can merge, and what to look at first.
 *
 *   node scripts/outside-prs.mjs                        print the verdict on every open pull request
 *   node scripts/outside-prs.mjs --pr 139               just this one
 *   node scripts/outside-prs.mjs --post                 also set the "Outside PR safety" status
 *   node scripts/outside-prs.mjs --pr 139 --read SHA --by NAME --post
 *                                                       record that NAME read that commit
 *
 * .github/workflows/outside-prs.yml runs it from main, so a pull request can't
 * change the rules it is judged by. It reads the list of changes through
 * GitHub's API with `gh`. It never downloads or runs a pull request's code.
 *
 * It can't tell good code from bad. It only passes changes that can't run
 * anything, and holds the rest for a person. See docs/outside-pull-requests.md.
 */
import { spawnSync } from "node:child_process";
import { appendFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

export const CONTEXT = "Outside PR safety";

/** Why a path matters. The first match wins, so the riskiest come first. */
const CARE = [
  [/^\.github\//i, "runs on GitHub's machines, some of it with our release keys"],
  [/(^|\/)(claude|agents|gemini)(\.local)?\.md$|(^|\/)\.(claude|cursor|codex|vscode|idea)\/|(^|\/)\.(mcp\.json|cursorrules)$/i, "instructions or settings that a coding agent or editor obeys"],
  [/(^|\/)(package(-lock)?\.json|npm-shrinkwrap\.json|\.npmrc|yarn\.lock|pnpm-lock\.yaml|cargo\.(toml|lock))$|(^|\/)\.cargo\/|(^|\/)rust-toolchain|^\.gitmodules$/i, "adds or changes code we download from others, or runs at install"],
  [/^(scripts|ci|packaging|site\/scripts)\/|(^|\/)build\.rs$|(^|\/)[^/]*\.config\.[cm]?[jt]s$|(^|\/)tsconfig[^/]*\.json$|\.(sh|command)$/i, "runs on your Mac when you build, test or release"],
  [/^src-tauri\/(capabilities\/|[^/]*\.plist$|tauri\.[^/]*json$|llama\/|voices\/)/i, "sets what the app may do, where updates come from, or which engine ships"],
  [/^src-tauri\/src\/(computer|connect|backup|jobs)(\/|\.rs$)|^src-tauri\/src\/(agent|tools?|hooks|claudehooks|rules|sandbox|shell|seatbelt|keychain|secrets?|hosted|mcp|plugins|marketplace|folders|ignore|updater?|loopback|cli_install)(\/|\.rs$)/i, "guards the user's files, keys, apps or approvals"],
  [/^(gallery|bench)\/|^src-tauri\/(recipes|lessons|kits|fixtures|probes|engine)\//i, "text or code that a model or the app acts on"],
];

const DOCS = /^[^/]+\.md$|^(docs|changes)\/.+\.(md|txt)$/i;
const SITE_DOCS = /^site\/src\/content\/docs\/[^/]+\.mdx$/i;
const PICTURES = /^(docs|site\/public)\/.+\.(png|jpe?g|gif|webp)$/i;

/** Characters nobody sees, which can make text read differently from what it is. */
const HIDDEN = /[\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u2069\uFEFF]|[\u{E0000}-\u{E007F}]/u;
/** Commands a reader might paste into Terminal. */
const COMMANDS = /\b(curl|wget|sudo|xattr|osascript|base64|eval|npx|chmod|launchctl|(ba|z)?sh -c|(brew|pip3?|npm|cargo) (install|i|add))\b|\brm -[a-z]*[rf]/i;
/** MDX is compiled into the site, so these run as code when it is built. */
const MDX_CODE = /[{<]|^\s*(import|export)\b/;
const LINK = /(?:[a-z][a-z0-9+.-]*:)?\/\/[^\s)>"'`\]|]+/gi;

function ourLink(link) {
  try {
    const url = new URL(link, "https://relative.invalid");
    if (url.protocol !== "https:" || url.username || url.port) return false;
    if (url.hostname === "outrein.com" || url.hostname === "www.outrein.com") return true;
    return url.hostname === "github.com" && /^\/mrlynn\/outrein(\/|$)/.test(url.pathname);
  } catch {
    return false;
  }
}

function careFor(path) {
  if (DOCS.test(path) || SITE_DOCS.test(path) || PICTURES.test(path)) {
    // A CLAUDE.md is a document by its name, and orders to an agent in effect.
    return CARE[1][0].test(path) ? CARE[1][1] : null;
  }
  return CARE.find(([pattern]) => pattern.test(path))?.[1] ?? "code, or a file the app or site uses";
}

/**
 * The reasons a person has to read this pull request. An empty list means it
 * only changes documents and pictures, with nothing in them that can run.
 *
 * `files` is GitHub's list of changed files. `modes` maps a path to its git
 * mode. `total` is how many files GitHub says changed.
 */
export function reasonsToRead({ files, modes = {}, total = files.length }) {
  const reasons = [];
  const add = (path, why) => reasons.push({ path, why });
  if (files.length < total) add("(the whole change)", `GitHub listed only ${files.length} of ${total} files`);

  for (const file of files) {
    const path = file.filename;
    const care = careFor(path) ?? (file.previous_filename ? careFor(file.previous_filename) : null);
    if (care) add(path, care);
    if (modes[path] === "120000") add(path, "a link to another file, not a real file");
    if (modes[path] === "160000") add(path, "pulls in another repository");
    if (modes[path] === "100755" && !care) add(path, "a document marked as a program");

    if (file.patch === undefined) {
      if (!PICTURES.test(path) && file.changes > 0) add(path, "too big or not text, so its changes aren't shown");
      continue;
    }
    const added = file.patch.split("\n").filter((line) => line.startsWith("+")).map((line) => line.slice(1));
    if (added.some((line) => HIDDEN.test(line))) add(path, "has invisible characters");
    if (care) continue;
    if (SITE_DOCS.test(path) && added.some((line) => MDX_CODE.test(line))) {
      add(path, "a site page with code or tags in it, which run when the site is built");
    }
    const command = added.map((line) => line.match(COMMANDS)?.[0]).find(Boolean);
    if (command) add(path, `tells people to run a command (${command})`);
    const links = [...new Set(added.flatMap((line) => line.match(LINK) ?? []))].filter((link) => !ourLink(link));
    if (links.length) add(path, `links outside Outrein: ${links.slice(0, 3).join(", ")}${links.length > 3 ? ` and ${links.length - 3} more` : ""}`);
  }
  return reasons;
}

/** The status for one pull request, from what is known about it. */
export function verdict({ fromHere, reasons }) {
  if (fromHere) return { state: "success", description: "From a branch in this repository" };
  if (!reasons.length) return { state: "success", description: "Only words and pictures, nothing that runs. Check that it's true." };
  const count = new Set(reasons.map((reason) => reason.path)).size;
  return { state: "pending", description: `A maintainer reads ${count === 1 ? "1 file" : `${count} files`} before this can merge` };
}

/** Names and links come from strangers, so keep them from acting as Markdown. */
export function plain(text) {
  const visible = String(text).replace(/[\p{Cc}\p{Cf}]/gu, "?").replaceAll("`", "'").replaceAll("|", "/");
  return `\`${visible}\``;
}

export function report(pull, reasons, result) {
  const lines = [`## #${pull.number} by ${plain(pull.user.login)}`, "", `${result.description.replace(/\.$/, "")}. Commit \`${pull.head.sha}\`.`, ""];
  if (reasons.length) {
    lines.push("| File | Why |", "| --- | --- |");
    for (const { path, why } of reasons) lines.push(`| ${plain(path)} | ${plain(why)} |`);
    lines.push("", `Once you have read it, run this workflow by hand with pull request ${pull.number} and that commit.`, "");
  }
  return lines.join("\n");
}

function api(path, fields) {
  const args = ["api", path];
  if (fields) for (const [key, value] of Object.entries(fields)) args.push("-f", `${key}=${value}`);
  const { status, stdout, stderr, error } = spawnSync("gh", args, { encoding: "utf8", maxBuffer: 256 * 1024 * 1024 });
  if (error) throw error;
  if (status !== 0) throw new Error(`gh api ${path}: ${stderr.trim()}`);
  return JSON.parse(stdout);
}

function pages(path) {
  const all = [];
  for (let page = 1; ; page++) {
    const some = api(`${path}${path.includes("?") ? "&" : "?"}per_page=100&page=${page}`);
    all.push(...some);
    if (some.length < 100) return all;
  }
}

function inspect(repo, pull) {
  const files = pages(`repos/${repo}/pulls/${pull.number}/files`);
  const tree = api(`repos/${repo}/git/trees/${pull.head.sha}?recursive=1`);
  const reasons = reasonsToRead({
    files,
    modes: Object.fromEntries(tree.tree.map((entry) => [entry.path, entry.mode])),
    total: api(`repos/${repo}/pulls/${pull.number}`).changed_files,
  });
  if (tree.truncated) reasons.push({ path: "(the whole change)", why: "too many files to check for links" });
  return reasons;
}

function main(argv) {
  const value = (name) => (argv.includes(name) ? argv[argv.indexOf(name) + 1] : "") || "";
  const repo = process.env.GITHUB_REPOSITORY || "mrlynn/outrein";
  const post = argv.includes("--post");
  const only = value("--pr");
  const read = value("--read").toLowerCase();
  if (only && !/^\d+$/.test(only)) throw new Error("--pr takes a pull request number");
  if (read && (!only || !/^[0-9a-f]{40}$/.test(read))) throw new Error("--read takes a full 40-character commit, along with --pr");

  const pulls = only ? [api(`repos/${repo}/pulls/${only}`)] : pages(`repos/${repo}/pulls?state=open`);
  let failed = false;
  for (const pull of pulls) {
    try {
      const { sha } = pull.head;
      if (read && read !== sha) throw new Error(`the newest commit is ${sha}, not the one you read. Read what changed since.`);
      const fromHere = pull.head.repo?.full_name === repo;
      const reasons = fromHere ? [] : inspect(repo, pull);
      const result = read
        ? { state: "success", description: `Read by ${value("--by") || "a maintainer"}` }
        : verdict({ fromHere, reasons });

      if (!fromHere) {
        const text = report(pull, read ? [] : reasons, result);
        console.log(text);
        if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);
      }
      if (!post) continue;
      // Statuses belong to one commit, so a new push always starts over. A
      // commit already marked as read stays that way.
      const now = pages(`repos/${repo}/commits/${sha}/statuses`).find((status) => status.context === CONTEXT);
      if (now && (now.state === "success" || now.state === result.state)) continue;
      const { GITHUB_SERVER_URL: server, GITHUB_RUN_ID: run } = process.env;
      api(`repos/${repo}/statuses/${sha}`, {
        context: CONTEXT,
        ...result,
        ...(run ? { target_url: `${server}/${repo}/actions/runs/${run}` } : {}),
      });
    } catch (error) {
      // One odd pull request must not keep the others from being checked.
      failed = true;
      console.error(`#${pull.number}: ${error.message}`);
    }
  }
  if (failed) process.exit(1);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
