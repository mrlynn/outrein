/** Pure helpers for `npm run release`. The CLI in release.mjs does git, gh, and prompts. */

export const PLACEHOLDER_PUBKEY = "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY";

export const REQUIRED_RELEASE_ASSETS = [
  "Outrein.dmg",
  "outrein-cli-macos-universal.tar.gz",
  "Outrein.app.tar.gz",
  "Outrein.app.tar.gz.sig",
  "latest.json",
  "SHA256SUMS.txt",
];

const VERSION_RE = /^\d+\.\d+\.\d+$/;
const BUMPS = new Set(["patch", "minor", "major"]);

export function isVersion(value) {
  return typeof value === "string" && VERSION_RE.test(value);
}

export function parseVersion(value) {
  if (!isVersion(value)) {
    throw new Error(`"${value}" is not a version like 0.4.0`);
  }
  const [major, minor, patch] = value.split(".").map(Number);
  return { major, minor, patch };
}

export function formatVersion({ major, minor, patch }) {
  return `${major}.${minor}.${patch}`;
}

export function compareVersions(a, b) {
  const left = parseVersion(a);
  const right = parseVersion(b);
  if (left.major !== right.major) return left.major - right.major;
  if (left.minor !== right.minor) return left.minor - right.minor;
  return left.patch - right.patch;
}

/** Next patch, minor, or major after `current`. */
export function bumpVersion(current, kind) {
  if (!BUMPS.has(kind)) {
    throw new Error(`"${kind}" is not patch, minor, or major`);
  }
  const next = parseVersion(current);
  switch (kind) {
    case "patch":
      next.patch += 1;
      break;
    case "minor":
      next.minor += 1;
      next.patch = 0;
      break;
    case "major":
      next.major += 1;
      next.minor = 0;
      next.patch = 0;
      break;
    default: {
      const exhaustive = kind;
      throw new Error(`unhandled bump ${exhaustive}`);
    }
  }
  return formatVersion(next);
}

export function tagName(version) {
  return `v${version}`;
}

/** The branch a release's pull request comes from. */
export function releaseBranch(version) {
  return `release/${tagName(version)}`;
}

/**
 * Parse `npm run release -- …` arguments.
 * `version` is an explicit X.Y.Z, a bump name, or null when omitted.
 */
export function parseArgs(argv) {
  const flags = { dryRun: false, publish: false, help: false };
  let version = null;
  for (const arg of argv) {
    if (arg === "--dry-run") flags.dryRun = true;
    else if (arg === "--publish") flags.publish = true;
    else if (arg === "--help" || arg === "-h") flags.help = true;
    else if (arg.startsWith("-")) {
      throw new Error(`Unknown option ${arg}. Try npm run release -- --help`);
    } else if (version) {
      throw new Error(`Pass one version or bump, not ${version} and ${arg}`);
    } else {
      version = arg;
    }
  }
  return { ...flags, version };
}

/**
 * Turn a CLI version argument into X.Y.Z.
 * `null` means the caller should suggest the next patch.
 */
export function resolveVersionArg(current, spec) {
  if (spec == null || spec === "") return null;
  if (BUMPS.has(spec)) return bumpVersion(current, spec);
  if (isVersion(spec)) return spec;
  throw new Error(
    `"${spec}" is not a version like 0.4.0, or patch, minor, or major`,
  );
}

export function changelogHasSection(markdown, version) {
  const escaped = version.replace(/\./g, "\\.");
  return new RegExp(`^## \\[${escaped}\\]`, "m").test(markdown);
}

export function unreleasedBody(markdown) {
  const match = markdown.match(
    /^## \[Unreleased\][^\n]*\n([\s\S]*?)(?=^## \[|\n\[[^\]]+\]: |$(?![\s\S]))/m,
  );
  if (!match) return "";
  return match[1].replace(/^\n+/, "").replace(/\n+$/, "");
}

export function unreleasedHasNotes(markdown) {
  const body = unreleasedBody(markdown);
  return body.split("\n").some((line) => /^\s*[-*] /.test(line) || /^### /.test(line));
}

/** Note files in `changes/`: every .md but the README. */
export function isChangeNote(name) {
  return /\.md$/i.test(name) && !/^readme\.md$/i.test(name);
}

/** What is wrong with a note file, or null when it is ready for the changelog. */
export function changeNoteProblem(text) {
  const lines = String(text ?? "").trim().split("\n");
  if (!lines[0]) return "it is empty";
  if (!lines[0].startsWith("- ")) return 'it must start with "- "';
  if (lines.some((line) => /^#/.test(line))) return "it must hold bullets only, with no headings";
  return null;
}

/** Order note names newest first. `newestFirst` is git's list; names it lacks go first. */
export function orderChangeNotes(names, newestFirst = []) {
  const rank = (name) => newestFirst.indexOf(name);
  return [...names].sort((a, b) => rank(a) - rank(b) || a.localeCompare(b));
}

/** The notes from `changes/`, then anything already under Unreleased. */
export function joinReleaseNotes(notes, unreleased = "") {
  return [...notes, unreleased]
    .map((text) => String(text).trim())
    .filter(Boolean)
    .join("\n");
}

export function isNoiseCommit(subject) {
  const text = String(subject ?? "").trim();
  if (!text) return true;
  return (
    /^Merge pull request #\d+/i.test(text) ||
    /^Merge remote-tracking branch /i.test(text) ||
    /^Merge branch /i.test(text) ||
    /^Merge commit /i.test(text)
  );
}

function bullet(text) {
  const trimmed = String(text).trim().replace(/^[-*]\s+/, "");
  return `- ${trimmed}`;
}

/**
 * Draft changelog notes. Prefer the Unreleased section when it already has
 * bullets; otherwise use merged PR titles, then leftover commit subjects.
 */
export function draftChangelogNotes({ unreleased = "", pullRequests = [], commits = [] } = {}) {
  const curated = String(unreleased).trim();
  if (curated && unreleasedHasNotes(`## [Unreleased]\n\n${curated}\n`)) {
    return curated;
  }

  const lines = [];
  const seen = new Set();
  const remember = (text) => {
    const key = text.trim().toLowerCase();
    if (!key || seen.has(key)) return false;
    seen.add(key);
    return true;
  };

  for (const pr of pullRequests) {
    const title = String(pr?.title ?? "").trim();
    if (/^Release \d+\.\d+\.\d+$/.test(title)) continue;
    if (!title || !remember(title)) continue;
    const number = pr?.number != null ? ` (#${pr.number})` : "";
    lines.push(bullet(`${title}${number}`));
  }

  for (const commit of commits) {
    const subject = String(commit?.subject ?? commit ?? "").trim();
    if (isNoiseCommit(subject) || !remember(subject)) continue;
    lines.push(bullet(subject));
  }

  if (!lines.length) {
    lines.push("- Maintenance and small fixes.");
  }
  return lines.join("\n");
}

export function formatChangelogSection(version, date, notes) {
  const body = String(notes).trim() || "- Maintenance and small fixes.";
  return `## [${version}] - ${date}\n\n${body}\n`;
}

function repoFromMarkdown(markdown, fallback) {
  const match = markdown.match(
    /https:\/\/github\.com\/([^/\s]+\/[^/\s]+)\/(?:compare|releases)\//,
  );
  return match ? match[1] : fallback;
}

function previousReleasedVersion(markdown, version) {
  const versions = [...markdown.matchAll(/^## \[(\d+\.\d+\.\d+)\]/gm)].map((m) => m[1]);
  const older = versions.filter((item) => compareVersions(item, version) < 0);
  older.sort(compareVersions);
  return older.at(-1) ?? null;
}

function upsertLink(markdown, label, url) {
  const line = `[${label}]: ${url}`;
  const pattern = new RegExp(`^\\[${label.replace(/\./g, "\\.")}\\]: .+$`, "m");
  if (pattern.test(markdown)) return markdown.replace(pattern, line);
  const firstLink = markdown.search(/^\[[^\]]+\]: /m);
  if (firstLink === -1) {
    const trimmed = markdown.replace(/\n*$/, "\n");
    return `${trimmed}\n${line}\n`;
  }
  return `${markdown.slice(0, firstLink)}${line}\n${markdown.slice(firstLink)}`;
}

/**
 * Insert `## [version]` after Unreleased, clear Unreleased, and refresh the
 * compare links at the bottom of CHANGELOG.md.
 */
export function applyChangelogRelease(
  markdown,
  { version, date, notes, previousVersion, repo } = {},
) {
  if (!isVersion(version)) throw new Error(`"${version}" is not a version like 0.4.0`);
  if (changelogHasSection(markdown, version)) return markdown;

  const slug = repo || repoFromMarkdown(markdown, "mrlynn/outrein");
  const previous = previousVersion || previousReleasedVersion(markdown, version);
  const section = formatChangelogSection(version, date, notes);
  let next = markdown;

  if (/^## \[Unreleased\]/m.test(next)) {
    next = next.replace(
      /^## \[Unreleased\][^\n]*\n[\s\S]*?(?=^## \[|\n\[[^\]]+\]: )/m,
      `## [Unreleased]\n\n${section}\n`,
    );
  } else if (/^## \[/m.test(next)) {
    next = next.replace(/^## \[/m, `${section}\n## [`);
  } else {
    next = `${next.replace(/\n*$/, "\n")}\n${section}`;
  }

  if (previous) {
    next = upsertLink(
      next,
      version,
      `https://github.com/${slug}/compare/v${previous}...v${version}`,
    );
    next = upsertLink(
      next,
      "Unreleased",
      `https://github.com/${slug}/compare/v${version}...HEAD`,
    );
  } else {
    next = upsertLink(
      next,
      version,
      `https://github.com/${slug}/releases/tag/v${version}`,
    );
    next = upsertLink(
      next,
      "Unreleased",
      `https://github.com/${slug}/compare/v${version}...HEAD`,
    );
  }

  return next.endsWith("\n") ? next : `${next}\n`;
}

export function isPlaceholderPubkey(pubkey) {
  const key = String(pubkey ?? "").trim();
  return !key || key === PLACEHOLDER_PUBKEY || key.startsWith("REPLACE_");
}

export function readUpdaterPubkey(tauriConf) {
  const data = typeof tauriConf === "string" ? JSON.parse(tauriConf) : tauriConf;
  return String(data?.plugins?.updater?.pubkey ?? "").trim();
}

/**
 * Evaluate a snapshot of the repo and tools. Each problem has a short message
 * and a command or action that fixes it.
 */
export function evaluatePreflight(state) {
  const problems = [];
  const add = (id, message, fix) => problems.push({ id, message, fix });

  if (state.detached) {
    add("branch", "HEAD is detached, so this is not the main branch.", "git checkout main");
  } else if (state.branch !== "main") {
    add(
      "branch",
      `You are on ${state.branch || "an unknown branch"}, not main.`,
      "git checkout main && git pull origin main",
    );
  }

  if (state.dirty) {
    const extra = state.dirtySummary ? ` (${state.dirtySummary})` : "";
    add(
      "dirty",
      `The working tree has uncommitted changes${extra}.`,
      "Commit or stash them, then run npm run release again.",
    );
  }

  if (state.fetchFailed) {
    add(
      "fetch",
      "Could not fetch origin, so this copy may be out of date.",
      "Check the network, then run: git fetch origin main --tags",
    );
  } else if (state.behind > 0 && state.ahead > 0) {
    add(
      "sync",
      `main and origin/main have diverged (${state.ahead} local, ${state.behind} remote).`,
      "git pull --rebase origin main",
    );
  } else if (state.behind > 0) {
    add(
      "behind",
      `main is ${state.behind} commit${state.behind === 1 ? "" : "s"} behind origin/main.`,
      "git pull origin main",
    );
  } else if (state.ahead > 0) {
    add(
      "ahead",
      `main has ${state.ahead} commit${state.ahead === 1 ? "" : "s"} that origin/main does not.`,
      "Keep them on a branch: git branch my-change && git reset --keep origin/main. Then open a pull request from it.",
    );
  }

  if (state.localTagExists || state.remoteTagExists) {
    const where = state.remoteTagExists ? "on origin" : "locally";
    add(
      "tag",
      `Tag ${state.tag} already exists ${where}.`,
      "Pick a new version, or delete the tag if this was a mistake.",
    );
  }

  if (!state.ghInstalled) {
    add("gh-missing", "GitHub CLI (gh) is not installed.", "brew install gh");
  } else if (!state.ghAuthenticated) {
    add("gh-auth", "GitHub CLI is not signed in.", "gh auth login");
  }

  if (isPlaceholderPubkey(state.pubkey)) {
    add(
      "pubkey",
      "The updater public key in src-tauri/tauri.conf.json is still the placeholder.",
      "npm run tauri signer generate -- -w ~/.tauri/outrein.key",
    );
  }

  if (state.gitIdentityMissing) {
    add(
      "git-identity",
      "Git does not know your name or email, so it cannot commit.",
      'git config user.name "Your Name" && git config user.email "you@example.com"',
    );
  }

  return { ok: problems.length === 0, problems };
}

/**
 * Where a release got to, so a second run carries on instead of starting over.
 * Pull requests from forks never count: anyone can name a branch release/v1.2.3.
 */
export function releaseProgress({ pullRequests = [], remoteBranch = false, localBranch = false } = {}) {
  const own = pullRequests.filter((pr) => pr.isCrossRepository === false && pr.baseRefName === "main");
  const merged = own.find((pr) => pr.state === "MERGED");
  if (merged) return { step: "tag", pr: merged };
  const open = own.find((pr) => pr.state === "OPEN");
  if (open) return { step: "merge", pr: open };
  if (remoteBranch) return own.length ? { step: "leftover", where: "origin" } : { step: "open", pr: null };
  if (localBranch) return { step: "leftover", where: "local" };
  return { step: "start", pr: null };
}

/** The workflow in ci.yml. A release waits for it even when no check is required. */
const CI_WORKFLOW = "CI";

/**
 * Whether a release's pull request can merge now. `all` and `required` are what
 * `gh pr checks --json name,bucket,workflow` lists. When GitHub requires some
 * checks, only those count; otherwise every check does.
 */
export function mergeDecision({ all = [], required = [], mergeState = "UNKNOWN" } = {}) {
  const checks = required.length ? required : all;
  const named = (...buckets) =>
    checks.filter((check) => buckets.includes(check.bucket)).map((check) => check.name);

  const failed = named("fail", "cancel");
  if (failed.length) return { action: "stop", reason: "failed", names: failed };
  if (mergeState === "DIRTY") return { action: "stop", reason: "conflict", names: [] };
  if (mergeState === "BEHIND") return { action: "stop", reason: "behind", names: [] };

  const pending = named("pending");
  if (pending.length) return { action: "wait", reason: "running", names: pending };
  if (!all.some((check) => check.workflow === CI_WORKFLOW)) {
    return { action: "wait", reason: "not-started", names: [] };
  }
  if (mergeState === "BLOCKED") return { action: "wait", reason: "blocked", names: [] };
  if (mergeState === "UNKNOWN") return { action: "wait", reason: "unknown", names: [] };
  return { action: "merge", reason: "ready", names: [] };
}

export function missingReleaseAssets(assetNames, required = REQUIRED_RELEASE_ASSETS) {
  const have = new Set(assetNames ?? []);
  return required.filter((name) => !have.has(name));
}

export function findFailedStep(jobs) {
  for (const job of jobs ?? []) {
    if (job.conclusion === "failure" || job.conclusion === "cancelled") {
      for (const step of job.steps ?? []) {
        if (step.conclusion === "failure" || step.conclusion === "cancelled") {
          return { job: job.name, step: step.name, url: job.url };
        }
      }
      return { job: job.name, step: job.name, url: job.url };
    }
  }
  return null;
}

/** EDITOR, then VISUAL, or null when neither is set. */
export function configuredEditor(env = {}) {
  const value = String(env.EDITOR || env.VISUAL || "").trim();
  return value || null;
}

/** The executable token from an editor command such as `code --wait`. */
export function editorBinaryName(command) {
  const trimmed = String(command ?? "").trim();
  if (!trimmed) return "";
  const quote = trimmed[0];
  if (quote === '"' || quote === "'") {
    const end = trimmed.indexOf(quote, 1);
    return end === -1 ? trimmed.slice(1) : trimmed.slice(1, end);
  }
  return trimmed.split(/\s+/)[0];
}

/**
 * True when the editor binary is on PATH, or is an existing path.
 * `exists` is injected so tests do not touch the real filesystem.
 */
export function editorCommandAvailable(
  command,
  { pathEnv = "", exists = () => false, delimiter = ":" } = {},
) {
  const binary = editorBinaryName(command);
  if (!binary) return false;
  if (binary.includes("/") || binary.includes("\\")) return Boolean(exists(binary));
  return String(pathEnv)
    .split(delimiter)
    .filter(Boolean)
    .some((dir) => exists(`${dir}/${binary}`));
}

/** True when the editor never started: missing command, not executable, and the like. */
export function editorLaunchFailed(result) {
  if (!result) return true;
  const code = result.error?.code;
  if (code === "ENOENT" || code === "EACCES" || code === "ENOTDIR" || code === "ENOEXEC" || code === "EPERM") {
    return true;
  }
  return result.status === 127 || result.status === 126;
}

/**
 * Decide whether changelog notes should open in the editor or fall back to a
 * printed draft and a yes/no prompt.
 *
 * `available` is whether the binary was found. `launch` is the spawn result
 * after an attempted open, or omitted before launch.
 */
export function decideNotesEditor({ editor, available, launch } = {}) {
  const command = configuredEditor({ EDITOR: editor });
  if (!command) {
    return { mode: "prompt", reason: "unset", message: null };
  }
  if (available === false || (launch && editorLaunchFailed(launch))) {
    return {
      mode: "prompt",
      reason: available === false ? "missing" : "launch-failed",
      message: `Couldn't open ${command}, so here are the notes instead`,
    };
  }
  if (launch && launch.status !== 0) {
    return {
      mode: "editor-failed",
      reason: "editor-exit",
      message: "The editor exited without saving the notes.",
    };
  }
  return { mode: "editor", reason: "ok", message: null };
}

export function helpText() {
  return `Release Outrein from the repo root.

  npm run release                 suggest the next patch and ask
  npm run release -- 0.4.0        release that version
  npm run release -- minor        bump minor, then release
  npm run release -- --dry-run    show every step, change nothing
  npm run release -- --publish    after the draft is built, publish it

The script checks that you are on a clean, up-to-date main, joins the notes in
changes/ into CHANGELOG.md, sets the version, and opens a pull request from
release/vX.Y.Z. When its checks pass, it merges that and pushes the tag. If it stops
partway, run it again with the same version and it carries on. The Release workflow then builds a draft GitHub release. Publishing is what makes
/releases/latest/download/latest.json available to installed copies.
`;
}
