#!/usr/bin/env node
/**
 * Cut an Outrein release from the repo root:
 *   npm run release
 *   npm run release -- 0.4.0 --publish
 *   npm run release -- --dry-run
 */
import { spawnSync } from "node:child_process";
import { accessSync, constants, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { createInterface } from "node:readline/promises";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  applyChangelogRelease,
  bumpVersion,
  changeNoteProblem,
  changelogHasSection,
  configuredEditor,
  decideNotesEditor,
  draftChangelogNotes,
  editorCommandAvailable,
  evaluatePreflight,
  findFailedStep,
  helpText,
  isChangeNote,
  joinReleaseNotes,
  mergeDecision,
  missingReleaseAssets,
  orderChangeNotes,
  parseArgs,
  readUpdaterPubkey,
  releaseBranch,
  releaseProgress,
  resolveVersionArg,
  tagName,
  unreleasedBody,
} from "./release-lib.mjs";
import { shaFromSums, writeCask } from "./update-cask.mjs";
import { pushCask, skipMessage, TAP_REPO } from "./push-cask.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const CHECK = "✓";
const CROSS = "✗";

function say(line = "") {
  console.log(line);
}

function ok(line) {
  say(`${CHECK} ${line}`);
}

function fail(line) {
  say(`${CROSS} ${line}`);
}

function run(command, args, options = {}) {
  return spawnSync(command, args, {
    cwd: root,
    encoding: "utf8",
    ...options,
  });
}

function runOut(command, args) {
  const result = run(command, args);
  if (result.error) throw result.error;
  return {
    status: result.status ?? 1,
    stdout: (result.stdout ?? "").trim(),
    stderr: (result.stderr ?? "").trim(),
  };
}

function git(args) {
  return runOut("git", args);
}

function gitOk(args) {
  const result = git(args);
  if (result.status !== 0) {
    throw new Error(result.stderr || result.stdout || `git ${args.join(" ")} failed`);
  }
  return result.stdout;
}

function commandExists(command) {
  const result = run(command, ["--version"]);
  return !result.error && result.status === 0;
}

function today() {
  const now = new Date();
  const pad = (n) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

function currentVersion() {
  const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  return pkg.version;
}

function originRepo() {
  const url = git(["remote", "get-url", "origin"]).stdout;
  const match = url.match(/github\.com[:/](.+?)(?:\.git)?$/);
  return match ? match[1] : "mrlynn/outrein";
}

function dirtySummary(porcelain) {
  const lines = porcelain.split("\n").filter(Boolean);
  if (!lines.length) return "";
  if (lines.length === 1) return lines[0].slice(3);
  return `${lines.length} files`;
}

async function ask(question) {
  if (!process.stdin.isTTY) {
    throw new Error(`${question} (no terminal to ask; pass the version, and --publish if you want)`);
  }
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  try {
    return (await rl.question(question)).trim();
  } finally {
    rl.close();
  }
}

async function confirm(question, defaultYes = true) {
  const hint = defaultYes ? "Y/n" : "y/N";
  const answer = (await ask(`${question} [${hint}] `)).toLowerCase();
  if (!answer) return defaultYes;
  return answer === "y" || answer === "yes";
}

function collectPreflight(version) {
  const tag = tagName(version);
  const fetch = git(["fetch", "origin", "--tags"]);
  const branch = git(["rev-parse", "--abbrev-ref", "HEAD"]).stdout;
  const porcelain = git(["status", "--porcelain"]).stdout;
  const originMain = git(["rev-parse", "origin/main"]);
  let ahead = 0;
  let behind = 0;
  if (originMain.status === 0) {
    const counts = git(["rev-list", "--left-right", "--count", "origin/main...HEAD"]).stdout;
    const [behindText, aheadText] = counts.split(/\s+/);
    behind = Number(behindText) || 0;
    ahead = Number(aheadText) || 0;
  }
  const localTag = git(["rev-parse", "-q", "--verify", `refs/tags/${tag}`]);
  const remoteTag = git(["ls-remote", "--tags", "origin", `refs/tags/${tag}`]);
  const ghInstalled = commandExists("gh");
  const ghAuthenticated = ghInstalled && runOut("gh", ["auth", "status"]).status === 0;
  const pubkey = readUpdaterPubkey(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8"));
  const name = git(["config", "user.name"]).stdout;
  const email = git(["config", "user.email"]).stdout;

  return {
    branch,
    detached: branch === "HEAD",
    dirty: porcelain.length > 0,
    dirtySummary: dirtySummary(porcelain),
    fetchFailed: fetch.status !== 0,
    ahead,
    behind,
    tag,
    localTagExists: localTag.status === 0,
    remoteTagExists: remoteTag.status === 0 && remoteTag.stdout.length > 0,
    ghInstalled,
    ghAuthenticated,
    pubkey,
    gitIdentityMissing: !name || !email,
  };
}

function printPreflight(result) {
  if (result.ok) {
    ok("On main");
    ok("Working tree is clean");
    ok("Up to date with origin/main");
    ok("Release tag is free");
    ok("GitHub CLI is signed in");
    ok("Updater public key is set");
    return;
  }
  for (const problem of result.problems) {
    fail(problem.message);
    if (problem.fix) say(`  ${problem.fix}`);
  }
}

function lastTag() {
  const described = git(["describe", "--tags", "--abbrev=0", "--match", "v*"]);
  return described.status === 0 ? described.stdout : null;
}

function commitsSince(tag) {
  const range = tag ? `${tag}..HEAD` : "HEAD";
  const log = git(["log", range, "--pretty=format:%s"]);
  if (log.status !== 0 || !log.stdout) return [];
  return log.stdout.split("\n").map((subject) => ({ subject }));
}

function mergedPullRequests(sinceIso) {
  const listed = runOut("gh", [
    "pr",
    "list",
    "--state",
    "merged",
    "--base",
    "main",
    "--limit",
    "100",
    "--json",
    "number,title,mergedAt",
  ]);
  if (listed.status !== 0 || !listed.stdout) return [];
  let rows = [];
  try {
    rows = JSON.parse(listed.stdout);
  } catch {
    return [];
  }
  if (!sinceIso) return rows;
  const since = Date.parse(sinceIso);
  return rows.filter((pr) => Date.parse(pr.mergedAt) >= since);
}

function tagDate(tag) {
  if (!tag) return null;
  const dated = git(["log", "-1", "--format=%cI", tag]);
  return dated.status === 0 ? dated.stdout : null;
}

function previousReleased(markdown, version) {
  const versions = [...markdown.matchAll(/^## \[(\d+\.\d+\.\d+)\]/gm)].map((match) => match[1]);
  return versions.find((item) => item !== version) ?? null;
}

function formatPreview(version, notes) {
  return `## [${version}] - ${today()}\n\n${notes.trim()}`;
}

function editorExists(file) {
  try {
    accessSync(file, constants.X_OK);
    return true;
  } catch {
    return existsSync(file);
  }
}

async function promptForNotes(version, draft, message) {
  const header = `## [${version}] - ${today()}\n\n`;
  say("");
  if (message) say(`  ${message}`);
  say(header + draft.trim());
  say("");
  if (!(await confirmNotes())) {
    throw new Error("Stopped so you can edit the notes in changes/ or CHANGELOG.md, then run npm run release again.");
  }
  return draft.trim();
}

async function confirmNotes() {
  const answer = (await ask("Use these notes? (Y/n) ")).toLowerCase();
  if (!answer) return true;
  return answer === "y" || answer === "yes";
}

function readEditedNotes(file, version) {
  const text = readFileSync(file, "utf8")
    .split("\n")
    .filter((line) => !line.startsWith("#"))
    .join("\n")
    .replace(new RegExp(`^## \\[${version.replace(/\./g, "\\.")}\\][^\\n]*\\n+`), "")
    .trim();
  if (!text) throw new Error("The changelog notes are empty.");
  return text;
}

async function editNotes(version, draft) {
  const editor = configuredEditor(process.env);
  const beforeLaunch = decideNotesEditor({
    editor,
    available: editor
      ? editorCommandAvailable(editor, {
          pathEnv: process.env.PATH ?? "",
          exists: editorExists,
          delimiter,
        })
      : false,
  });
  if (beforeLaunch.mode === "prompt") {
    return promptForNotes(version, draft, beforeLaunch.message);
  }

  const header = `## [${version}] - ${today()}\n\n`;
  const dir = mkdtempSync(join(tmpdir(), "outrein-release-"));
  const file = join(dir, "NOTES.md");
  writeFileSync(
    file,
    `${header}${draft.trim()}\n\n# Lines starting with # are ignored.\n# Save and close to keep these notes.\n`,
  );
  say(`  Opening notes in ${editor}`);
  const edited = spawnSync(`${editor} ${JSON.stringify(file)}`, {
    cwd: root,
    stdio: "inherit",
    shell: true,
  });
  const afterLaunch = decideNotesEditor({ editor, available: true, launch: edited });
  if (afterLaunch.mode === "prompt") {
    return promptForNotes(version, draft, afterLaunch.message);
  }
  if (afterLaunch.mode === "editor-failed") {
    throw new Error(afterLaunch.message);
  }
  return readEditedNotes(file, version);
}

function readChangelog() {
  return readFileSync(join(root, "CHANGELOG.md"), "utf8");
}

/** The notes waiting in changes/, newest first. */
function changeNotes() {
  const dir = join(root, "changes");
  const names = existsSync(dir) ? readdirSync(dir).filter(isChangeNote) : [];
  const added = git(["log", "--diff-filter=A", "--format=", "--name-only", "--", "changes"]);
  const newestFirst =
    added.status === 0 ? added.stdout.split("\n").map((path) => path.replace(/^changes\//, "")) : [];
  return orderChangeNotes(names, newestFirst).map((name) => {
    const text = readFileSync(join(dir, name), "utf8");
    const problem = changeNoteProblem(text);
    if (problem) throw new Error(`changes/${name} can't go in the changelog: ${problem}.`);
    return { file: join(dir, name), text };
  });
}

async function ensureChangelog(version, dryRun) {
  const markdown = readChangelog();
  const waiting = changeNotes();
  if (changelogHasSection(markdown, version)) {
    ok(`CHANGELOG.md already has a ## [${version}] section`);
    if (waiting.length) say(`  Left ${waiting.length} notes in changes/ for the next release.`);
    return;
  }

  const previousTag = lastTag();
  const notes = draftChangelogNotes({
    unreleased: joinReleaseNotes(
      waiting.map((note) => note.text),
      unreleasedBody(markdown),
    ),
    pullRequests: mergedPullRequests(tagDate(previousTag)),
    commits: commitsSince(previousTag),
  });
  ok(`CHANGELOG.md has no ## [${version}] section yet`);
  say("  Drafted notes from changes/ and Unreleased, or from merged pull requests and commits since the last tag.");

  if (dryRun) {
    say("");
    say(formatPreview(version, notes));
    say("");
    ok("Would write those notes into CHANGELOG.md");
    if (waiting.length) ok(`Would delete ${waiting.length} note files from changes/`);
    return;
  }

  const edited = await editNotes(version, notes);
  const previousVersion =
    currentVersion() === version ? previousReleased(markdown, version) : currentVersion();
  const next = applyChangelogRelease(markdown, {
    version,
    date: today(),
    notes: edited,
    previousVersion,
    repo: originRepo(),
  });
  writeFileSync(join(root, "CHANGELOG.md"), next);
  for (const note of waiting) rmSync(note.file);
  ok(`Wrote ## [${version}] to CHANGELOG.md`);
  if (waiting.length) ok(`Deleted ${waiting.length} note files from changes/`);
}

function setVersion(version, dryRun) {
  if (dryRun) {
    ok(`Would run npm run version:set ${version}`);
    return;
  }
  const result = run("npm", ["run", "version:set", version], { stdio: "inherit" });
  if (result.status !== 0) throw new Error(`npm run version:set ${version} failed`);
  ok(`Set the version to ${version}`);
}

function ghJson(args) {
  const result = runOut("gh", args);
  if (result.status !== 0) throw new Error(result.stderr || `gh ${args.slice(0, 2).join(" ")} failed`);
  return JSON.parse(result.stdout);
}

function branchExists(branch) {
  const local = git(["rev-parse", "-q", "--verify", `refs/heads/${branch}`]);
  const remote = git(["ls-remote", "--heads", "origin", `refs/heads/${branch}`]);
  if (remote.status !== 0) throw new Error(remote.stderr || "Could not read the branches on origin");
  return { localBranch: local.status === 0, remoteBranch: remote.stdout.length > 0 };
}

/** How far an earlier run of this version got. */
function findProgress(version) {
  const branch = releaseBranch(version);
  const progress = releaseProgress({
    ...branchExists(branch),
    pullRequests: ghJson([
      "pr",
      "list",
      "--head",
      branch,
      "--state",
      "all",
      "--json",
      "number,url,state,baseRefName,isCrossRepository",
    ]),
  });
  if (progress.step === "leftover") {
    const fix =
      progress.where === "origin"
        ? `git push origin --delete ${branch}`
        : `git push origin ${branch} to carry on with it, or git branch -D ${branch} to start over`;
    throw new Error(`A branch named ${branch} is left from an earlier run. ${fix}`);
  }
  return progress;
}

/** Commit the release on its own branch and push it. Leaves you on main. */
function pushReleaseBranch(version, dryRun) {
  const branch = releaseBranch(version);
  const message = `Release ${version}`;
  if (dryRun) {
    ok(`Would commit "${message}" on ${branch} and push it`);
    return;
  }
  gitOk(["switch", "-c", branch]);
  let committed = false;
  try {
    gitOk([
      "add",
      "CHANGELOG.md",
      "changes",
      "package.json",
      "package-lock.json",
      "src-tauri/tauri.conf.json",
      "src-tauri/Cargo.toml",
      "src-tauri/Cargo.lock",
    ]);
    gitOk(["commit", "-m", message]);
    committed = true;
    ok(`Committed "${message}" on ${branch}`);
    gitOk(["push", "origin", branch]);
    ok(`Pushed ${branch}`);
  } catch (error) {
    gitOk(["switch", "main"]);
    if (!committed) git(["branch", "-D", branch]);
    throw error;
  }
  gitOk(["switch", "main"]);
  git(["branch", "-D", branch]);
}

function openPullRequest(version, dryRun) {
  if (dryRun) {
    ok("Would open a pull request into main");
    return null;
  }
  const branch = releaseBranch(version);
  const created = runOut("gh", [
    "pr",
    "create",
    "--base",
    "main",
    "--head",
    branch,
    "--title",
    `Release ${version}`,
    "--body",
    `Sets the version to ${version} and moves the notes in changes/ into CHANGELOG.md. Opened by npm run release, which merges it when the checks pass and then pushes ${tagName(version)}.`,
  ]);
  if (created.status !== 0) {
    throw new Error(`${created.stderr || "Could not open the pull request."}\n  Run npm run release -- ${version} to try again.`);
  }
  const { pr } = findProgress(version);
  if (!pr) throw new Error(`Could not find the pull request. Run npm run release -- ${version} to carry on.`);
  ok(`Opened pull request #${pr.number}`);
  say(`  ${pr.url}`);
  return pr;
}

function prChecks(number, extra = []) {
  // gh exits with an error when there are no checks to list yet.
  const listed = runOut("gh", ["pr", "checks", String(number), ...extra, "--json", "name,bucket,workflow"]);
  return listed.status === 0 && listed.stdout ? JSON.parse(listed.stdout) : [];
}

function stopMessage(decision, version) {
  const again = `then run npm run release -- ${version} to carry on.`;
  if (decision.reason === "failed") {
    return `These checks failed: ${decision.names.join(", ")}. Re-run them, or fix the cause on ${releaseBranch(version)}, ${again}`;
  }
  if (decision.reason === "conflict") {
    return `The pull request conflicts with main. Merge main into ${releaseBranch(version)}, ${again}`;
  }
  return `The pull request is behind main. Press Update branch on it, ${again}`;
}

const POLL_MS = Number(process.env.OUTREIN_RELEASE_POLL_MS) || 15_000;
const MAX_POLLS = 240;
/** Polls to allow GitHub to catch up when the checks are done but it still blocks the merge. */
const MAX_BLOCKED = 12;

/** Wait for the checks, then merge. Uses no admin override, so branch rules hold. */
async function mergeWhenReady(version, pr, dryRun) {
  if (dryRun) {
    ok("Would merge it when its checks pass");
    return;
  }
  const number = String(pr.number);
  say("  Waiting for the checks. You can stop here and run the same version again later.");
  let last = "";
  let blocked = 0;
  for (let poll = 0; poll < MAX_POLLS; poll++) {
    if (poll) await sleep(POLL_MS);
    const view = runOut("gh", ["pr", "view", number, "--json", "state,mergeStateStatus,headRefOid"]);
    if (view.status !== 0) continue; // a dropped connection; try again
    const now = JSON.parse(view.stdout);
    if (now.state === "MERGED") {
      ok(`Pull request #${number} is merged`);
      return;
    }
    if (now.state !== "OPEN") throw new Error(`Pull request #${number} was closed without merging.`);

    const decision = mergeDecision({
      all: prChecks(number),
      required: prChecks(number, ["--required"]),
      mergeState: now.mergeStateStatus,
    });
    if (decision.action === "stop") throw new Error(stopMessage(decision, version));
    if (decision.action === "merge") {
      const merged = runOut("gh", ["pr", "merge", number, "--merge", "--match-head-commit", now.headRefOid]);
      if (merged.status !== 0) throw new Error(merged.stderr || `Could not merge pull request #${number}`);
      ok(`Merged pull request #${number}`);
      return;
    }
    blocked = decision.reason === "blocked" ? blocked + 1 : 0;
    if (blocked > MAX_BLOCKED) {
      throw new Error(
        `The checks passed, but GitHub still blocks the merge. See why at ${pr.url}, then run npm run release -- ${version} to carry on.`,
      );
    }
    const line = decision.names.length ? `Running: ${decision.names.join(", ")}` : "";
    if (line && line !== last) say(`  ${line}`);
    last = line || last;
  }
  throw new Error(`The checks did not finish in time. Run npm run release -- ${version} to carry on.`);
}

/** Tag the merged release and push the tag. Returns the commit it points at. */
function tagRelease(version, pr, dryRun) {
  const tag = tagName(version);
  if (dryRun) {
    ok(`Would tag ${tag} and push it`);
    return null;
  }
  gitOk(["pull", "--ff-only", "origin", "main"]);
  const merged = ghJson(["pr", "view", String(pr.number), "--json", "state,headRefOid,mergeCommit"]);
  if (merged.state !== "MERGED") throw new Error(`Pull request #${pr.number} is not merged yet.`);

  // The release commit holds what the checks ran on, without anything merged
  // meanwhile. A squash merge leaves it off main, so tag the merge instead.
  const onMain = git(["merge-base", "--is-ancestor", merged.headRefOid, "origin/main"]).status === 0;
  const sha = onMain ? merged.headRefOid : merged.mergeCommit.oid;
  const tagged = JSON.parse(gitOk(["show", `${sha}:package.json`])).version;
  if (tagged !== version) throw new Error(`${sha.slice(0, 7)} is version ${tagged}, not ${version}, so it was not tagged.`);

  gitOk(["tag", "-a", tag, "-m", `Release ${version}`, sha]);
  const pushed = git(["push", "origin", tag]);
  if (pushed.status !== 0) {
    git(["tag", "-d", tag]); // so the next run can try again
    throw new Error(`${pushed.stderr}\n  Run npm run release -- ${version} to try again.`);
  }
  ok(`Tagged ${tag} and pushed it`);
  git(["push", "origin", "--delete", releaseBranch(version)]); // tidy up; fine if it is gone
  return sha;
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function findReleaseRun(tag, sha) {
  for (let attempt = 0; attempt < 36; attempt++) {
    const listed = runOut("gh", [
      "run",
      "list",
      "--workflow",
      "release.yml",
      "--limit",
      "20",
      "--json",
      "databaseId,headBranch,event,status,conclusion,url,displayTitle,headSha,createdAt",
    ]);
    if (listed.status === 0 && listed.stdout) {
      const runs = JSON.parse(listed.stdout);
      const match = runs.find(
        (run) =>
          run.headBranch === tag ||
          run.headSha === sha ||
          String(run.displayTitle ?? "").includes(tag),
      );
      if (match) return match;
    }
    await sleep(5000);
  }
  throw new Error(`The Release workflow for ${tag} did not start. Check the Actions tab.`);
}

async function watchWorkflow(tag, sha, dryRun) {
  if (dryRun) {
    ok("Would watch the Release workflow");
    return;
  }
  say("  Waiting for the Release workflow to start…");
  const runInfo = await findReleaseRun(tag, sha);
  say(`  ${runInfo.url}`);
  const watched = spawnSync("gh", ["run", "watch", String(runInfo.databaseId), "--exit-status"], {
    cwd: root,
    stdio: "inherit",
  });
  if (watched.status !== 0) {
    const viewed = runOut("gh", ["run", "view", String(runInfo.databaseId), "--json", "jobs,url"]);
    let failed = null;
    let url = runInfo.url;
    if (viewed.status === 0 && viewed.stdout) {
      const data = JSON.parse(viewed.stdout);
      url = data.url || url;
      failed = findFailedStep(data.jobs);
    }
    if (failed) fail(`Release workflow failed at "${failed.step}"`);
    else fail("Release workflow failed");
    say(`  ${url}`);
    throw new Error("The draft release was not published.");
  }
  ok("Release workflow finished");
}

function readRelease(tag) {
  const viewed = runOut("gh", [
    "release",
    "view",
    tag,
    "--json",
    "url,isDraft,isPrerelease,assets,tagName",
  ]);
  if (viewed.status !== 0) {
    throw new Error(viewed.stderr || `Could not read the GitHub release for ${tag}`);
  }
  return JSON.parse(viewed.stdout);
}

function verifyDraft(tag, dryRun) {
  if (dryRun) {
    ok("Would check the draft for Outrein.dmg, the updater archive and signature, and latest.json");
    return;
  }
  const release = readRelease(tag);
  const names = (release.assets ?? []).map((asset) => asset.name);
  const missing = missingReleaseAssets(names);
  if (missing.length) {
    fail(`The draft is missing ${missing.join(", ")}`);
    say(`  ${release.url}`);
    throw new Error("The draft release is incomplete.");
  }
  if (!release.isDraft) ok("Release is already published");
  else ok("Draft has the disk image, updater archive, signature, and latest.json");
}

function updateCaskFromRelease(tag, version, dryRun) {
  if (dryRun) {
    ok("Would write packaging/homebrew/Casks/outrein.rb from the published Outrein.dmg checksum");
    if (process.env.HOMEBREW_TAP_TOKEN) say(`  Would push Casks/outrein.rb to ${TAP_REPO}.`);
    else say(`  ${skipMessage()}`);
    return;
  }
  const dir = mkdtempSync(join(tmpdir(), "outrein-cask-"));
  const got = run("gh", ["release", "download", tag, "--pattern", "SHA256SUMS.txt", "--dir", dir, "--clobber"]);
  if (got.status !== 0) {
    throw new Error((got.stderr || "").trim() || "Could not download SHA256SUMS.txt to update the Homebrew cask.");
  }
  writeCask(version, shaFromSums(readFileSync(join(dir, "SHA256SUMS.txt"), "utf8")));
  ok("Updated packaging/homebrew/Casks/outrein.rb");
  const pushed = pushCask();
  if (pushed.skipped) say("  The published release is ready. The tap updates once HOMEBREW_TAP_TOKEN is set.");
  else ok(`Pushed the cask to ${TAP_REPO}`);
}

function publishRelease(tag, dryRun) {
  if (dryRun) {
    ok("Would publish the release, not as a prerelease");
    return `https://github.com/${originRepo()}/releases/tag/${tag}`;
  }
  const edited = runOut("gh", ["release", "edit", tag, "--draft=false", "--prerelease=false"]);
  if (edited.status !== 0) {
    throw new Error(edited.stderr || `Could not publish ${tag}`);
  }
  const release = readRelease(tag);
  if (release.isDraft || release.isPrerelease) {
    throw new Error("The release is still a draft or marked prerelease, so latest.json will not resolve.");
  }
  ok("Published the release");
  say(`  ${release.url}`);
  return release.url;
}

async function chooseVersion(spec, dryRun) {
  const current = currentVersion();
  const resolved = resolveVersionArg(current, spec);
  if (resolved) return { version: resolved, asked: false };

  const suggested = bumpVersion(current, "patch");
  if (dryRun || !process.stdin.isTTY) {
    say(`  Current version is ${current}. Next patch is ${suggested}.`);
    return { version: suggested, asked: false };
  }

  say(`  Current version is ${current}.`);
  const answer = await ask(
    `  Press Return for ${suggested}, or type a version or patch/minor/major: `,
  );
  if (!answer) return { version: suggested, asked: true };
  return { version: resolveVersionArg(current, answer), asked: true };
}

async function main() {
  let args;
  try {
    args = parseArgs(process.argv.slice(2));
  } catch (error) {
    fail(error.message);
    process.exit(1);
  }

  if (args.help) {
    say(helpText());
    return;
  }

  say("Releasing Outrein");
  say("");

  let version;
  try {
    ({ version } = await chooseVersion(args.version, args.dryRun));
  } catch (error) {
    fail(error.message);
    process.exit(1);
  }

  ok(`Releasing ${version}`);

  if (args.dryRun) {
    say("  Dry run: nothing will be written, committed, tagged, pushed, or published.");
    say("");
  }

  const preflight = evaluatePreflight(collectPreflight(version));
  printPreflight(preflight);
  if (!preflight.ok) {
    say("");
    fail("Fix the problems above, then run npm run release again.");
    process.exit(1);
  }

  try {
    const { step, pr: found } = findProgress(version);
    if (step !== "start") ok(`Carrying on with the release already on ${found ? `pull request #${found.number}` : releaseBranch(version)}`);
    if (step === "start") {
      await ensureChangelog(version, args.dryRun);
      setVersion(version, args.dryRun);
      pushReleaseBranch(version, args.dryRun);
    }
    const pr = found ?? openPullRequest(version, args.dryRun);
    if (step !== "tag") await mergeWhenReady(version, pr, args.dryRun);
    const sha = tagRelease(version, pr, args.dryRun);

    let publish = args.publish;
    if (!publish && !args.dryRun) {
      say("");
      publish = await confirm(
        "Watch the Release workflow and publish the draft when it is ready?",
        false,
      );
    } else if (!publish && args.dryRun) {
      say("");
      say("  Publish was not requested. A real run would ask, or you can pass --publish.");
    }

    if (publish || (args.dryRun && args.publish)) {
      await watchWorkflow(tagName(version), sha, args.dryRun);
      verifyDraft(tagName(version), args.dryRun);
      const url = publishRelease(tagName(version), args.dryRun);
      if (args.dryRun) say(`  ${url}`);
      updateCaskFromRelease(tagName(version), version, args.dryRun);
    } else if (!args.dryRun) {
      say("");
      say("  The tag is pushed. When the draft is ready, review it and publish,");
      say("  or run the same command with --publish after the workflow finishes.");
      say("  Installed copies only see latest.json after the release is published.");
    }

    say("");
    if (args.dryRun) ok("Dry run finished. Nothing changed.");
    else ok(`Release ${version} is on its way.`);
  } catch (error) {
    say("");
    fail(error.message);
    process.exit(1);
  }
}

const entry =
  process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (entry) {
  main();
}
