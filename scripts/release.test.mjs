import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
  applyChangelogRelease,
  bumpVersion,
  changeNoteProblem,
  changelogHasSection,
  configuredEditor,
  decideNotesEditor,
  draftChangelogNotes,
  editorBinaryName,
  editorCommandAvailable,
  editorLaunchFailed,
  evaluatePreflight,
  findFailedStep,
  isChangeNote,
  isPlaceholderPubkey,
  joinReleaseNotes,
  mergeDecision,
  missingReleaseAssets,
  orderChangeNotes,
  parseArgs,
  releaseBranch,
  releaseProgress,
  resolveVersionArg,
  unreleasedBody,
  unreleasedHasNotes,
} from "./release-lib.mjs";

const CHANGELOG = `# Changelog

All notable changes to Outrein are written down here.

## [Unreleased]

- Outrein can update itself.
- The Update ready sheet shows release notes as formatted text.

## [0.3.0] - 2026-12-21

- First engine release.

[Unreleased]: https://github.com/mrlynn/outrein/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/mrlynn/outrein/compare/v0.2.0...v0.3.0
`;

const ready = {
  branch: "main",
  detached: false,
  dirty: false,
  fetchFailed: false,
  ahead: 0,
  behind: 0,
  tag: "v0.3.1",
  localTagExists: false,
  remoteTagExists: false,
  ghInstalled: true,
  ghAuthenticated: true,
  pubkey: "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IHRlc3QK",
  gitIdentityMissing: false,
};

describe("bumpVersion", () => {
  it("bumps patch, minor, and major", () => {
    expect(bumpVersion("0.3.0", "patch")).toBe("0.3.1");
    expect(bumpVersion("0.3.9", "minor")).toBe("0.4.0");
    expect(bumpVersion("0.3.9", "major")).toBe("1.0.0");
  });

  it("rejects unknown bump names and bad versions", () => {
    expect(() => bumpVersion("0.3.0", "build")).toThrow(/patch, minor, or major/);
    expect(() => bumpVersion("0.3", "patch")).toThrow(/not a version/);
  });
});

describe("parseArgs and resolveVersionArg", () => {
  it("reads a version, bump, and flags", () => {
    expect(parseArgs(["0.4.0", "--publish", "--dry-run"])).toEqual({
      dryRun: true,
      publish: true,
      help: false,
      version: "0.4.0",
    });
    expect(parseArgs(["minor"]).version).toBe("minor");
    expect(parseArgs([]).version).toBeNull();
  });

  it("rejects unknown options and two versions", () => {
    expect(() => parseArgs(["--fast"])).toThrow(/Unknown option/);
    expect(() => parseArgs(["0.4.0", "patch"])).toThrow(/one version/);
  });

  it("resolves bumps against the current version", () => {
    expect(resolveVersionArg("0.3.0", null)).toBeNull();
    expect(resolveVersionArg("0.3.0", "patch")).toBe("0.3.1");
    expect(resolveVersionArg("0.3.0", "0.4.0")).toBe("0.4.0");
    expect(() => resolveVersionArg("0.3.0", "next")).toThrow(/not a version/);
  });
});

describe("changelog drafting", () => {
  it("finds a version section and the Unreleased notes", () => {
    expect(changelogHasSection(CHANGELOG, "0.3.0")).toBe(true);
    expect(changelogHasSection(CHANGELOG, "0.3.1")).toBe(false);
    expect(unreleasedHasNotes(CHANGELOG)).toBe(true);
    expect(unreleasedBody(CHANGELOG)).toContain("Outrein can update itself.");
  });

  it("prefers Unreleased notes when they already exist", () => {
    const notes = draftChangelogNotes({
      unreleased: unreleasedBody(CHANGELOG),
      pullRequests: [{ number: 23, title: "Render update notes as markdown" }],
      commits: [{ subject: "Add Tauri updater checks" }],
    });
    expect(notes).toContain("Outrein can update itself.");
    expect(notes).not.toContain("(#23)");
  });

  it("drafts from merged pull requests and leftover commits", () => {
    const notes = draftChangelogNotes({
      unreleased: "",
      pullRequests: [
        { number: 23, title: "Render update notes as markdown" },
        { number: 22, title: "Add Tauri updater checks" },
      ],
      commits: [
        { subject: "Merge pull request #23 from mrlynn/cursor/update-notes" },
        { subject: "Add Tauri updater checks" },
        { subject: "Order the changelog's unreleased notes" },
      ],
    });
    expect(notes).toBe(
      [
        "- Render update notes as markdown (#23)",
        "- Add Tauri updater checks (#22)",
        "- Order the changelog's unreleased notes",
      ].join("\n"),
    );
  });

  it("writes a new section, clears Unreleased, and updates compare links", () => {
    const next = applyChangelogRelease(CHANGELOG, {
      version: "0.4.0",
      date: "2026-12-22",
      notes: "- Outrein can update itself.",
      previousVersion: "0.3.0",
      repo: "mrlynn/outrein",
    });
    expect(changelogHasSection(next, "0.4.0")).toBe(true);
    expect(next).toContain("## [0.4.0] - 2026-12-22");
    expect(next).toContain("## [Unreleased]\n\n## [0.4.0]");
    expect(next).not.toMatch(/## \[Unreleased\]\n\n- Outrein can update itself/);
    expect(next).toContain("[Unreleased]: https://github.com/mrlynn/outrein/compare/v0.4.0...HEAD");
    expect(next).toContain("[0.4.0]: https://github.com/mrlynn/outrein/compare/v0.3.0...v0.4.0");
    expect(applyChangelogRelease(next, { version: "0.4.0", date: "2026-12-22", notes: "- again" })).toBe(
      next,
    );
  });
});

describe("notes in changes/", () => {
  it("every note waiting there is ready for the changelog", () => {
    const dir = join(process.cwd(), "changes");
    for (const name of readdirSync(dir).filter(isChangeNote)) {
      const problem = changeNoteProblem(readFileSync(join(dir, name), "utf8"));
      expect(problem, `changes/${name}: ${problem}`).toBeNull();
    }
  });

  it("skips the README and other files", () => {
    expect(["README.md", "a.md", ".DS_Store"].filter(isChangeNote)).toEqual(["a.md"]);
  });

  it("says what is wrong with a note", () => {
    expect(changeNoteProblem("- **Fixed.** It works.\n- And this.\n")).toBeNull();
    expect(changeNoteProblem("\n")).toMatch(/empty/);
    expect(changeNoteProblem("Fixed it")).toMatch(/start with/);
    expect(changeNoteProblem("- Fixed\n\n## [0.4.0]")).toMatch(/headings/);
  });

  it("puts new notes first, ahead of what is already under Unreleased", () => {
    expect(orderChangeNotes(["old.md", "new.md", "b.md", "a.md"], ["new.md", "old.md"])).toEqual([
      "a.md",
      "b.md",
      "new.md",
      "old.md",
    ]);
    const joined = joinReleaseNotes(["- New.\n", "- Old.\n"], unreleasedBody(CHANGELOG));
    expect(joined.split("\n").slice(0, 3)).toEqual(["- New.", "- Old.", "- Outrein can update itself."]);
    expect(joinReleaseNotes([], "")).toBe("");
    expect(draftChangelogNotes({ unreleased: joined, commits: [{ subject: "Other" }] })).toBe(joined);
  });
});

describe("preflight", () => {
  it("accepts a clean, up-to-date main with gh and a real pubkey", () => {
    expect(evaluatePreflight(ready)).toEqual({ ok: true, problems: [] });
  });

  it("explains each failed check and the fix", () => {
    const result = evaluatePreflight({
      ...ready,
      branch: "cursor/wip",
      dirty: true,
      dirtySummary: "CHANGELOG.md",
      behind: 2,
      remoteTagExists: true,
      ghInstalled: true,
      ghAuthenticated: false,
      pubkey: "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY",
    });
    expect(result.ok).toBe(false);
    expect(result.problems.map((problem) => problem.id)).toEqual([
      "branch",
      "dirty",
      "behind",
      "tag",
      "gh-auth",
      "pubkey",
    ]);
    expect(result.problems.find((problem) => problem.id === "gh-auth").fix).toBe("gh auth login");
    expect(result.problems.find((problem) => problem.id === "pubkey").fix).toContain(
      "tauri signer generate",
    );
  });

  it("asks to install gh when it is missing", () => {
    const result = evaluatePreflight({ ...ready, ghInstalled: false, ghAuthenticated: false });
    expect(result.problems).toEqual([
      {
        id: "gh-missing",
        message: "GitHub CLI (gh) is not installed.",
        fix: "brew install gh",
      },
    ]);
  });

  it("treats placeholder and empty updater keys as unset", () => {
    expect(isPlaceholderPubkey("")).toBe(true);
    expect(isPlaceholderPubkey("REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY")).toBe(true);
    expect(isPlaceholderPubkey("REPLACE_ME")).toBe(true);
    expect(isPlaceholderPubkey(ready.pubkey)).toBe(false);
  });
});

describe("changelog editor fallback", () => {
  it("reads EDITOR before VISUAL, and treats both unset as empty", () => {
    expect(configuredEditor({ EDITOR: "vim", VISUAL: "code --wait" })).toBe("vim");
    expect(configuredEditor({ VISUAL: "nano" })).toBe("nano");
    expect(configuredEditor({})).toBeNull();
    expect(configuredEditor({ EDITOR: "  " })).toBeNull();
  });

  it("takes the executable name from a command with arguments", () => {
    expect(editorBinaryName("code --wait")).toBe("code");
    expect(editorBinaryName('"/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code" --wait')).toBe(
      "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
    );
  });

  it("falls back when EDITOR is unset or the command is missing", () => {
    expect(decideNotesEditor({ editor: null })).toEqual({
      mode: "prompt",
      reason: "unset",
      message: null,
    });
    expect(decideNotesEditor({ editor: "code --wait", available: false })).toEqual({
      mode: "prompt",
      reason: "missing",
      message: "Couldn't open code --wait, so here are the notes instead",
    });
  });

  it("falls back when the editor fails to launch", () => {
    expect(editorLaunchFailed({ status: 127 })).toBe(true);
    expect(editorLaunchFailed({ status: 126 })).toBe(true);
    expect(editorLaunchFailed({ error: { code: "ENOENT" } })).toBe(true);
    expect(editorLaunchFailed({ status: 1 })).toBe(false);
    expect(decideNotesEditor({ editor: "code --wait", available: true, launch: { status: 127 } })).toEqual({
      mode: "prompt",
      reason: "launch-failed",
      message: "Couldn't open code --wait, so here are the notes instead",
    });
  });

  it("keeps the real editor when it opens, and fails only if that editor exits dirty", () => {
    expect(decideNotesEditor({ editor: "vim", available: true })).toEqual({
      mode: "editor",
      reason: "ok",
      message: null,
    });
    expect(decideNotesEditor({ editor: "vim", available: true, launch: { status: 0 } })).toEqual({
      mode: "editor",
      reason: "ok",
      message: null,
    });
    expect(decideNotesEditor({ editor: "vim", available: true, launch: { status: 1 } })).toEqual({
      mode: "editor-failed",
      reason: "editor-exit",
      message: "The editor exited without saving the notes.",
    });
  });

  it("looks up the editor binary on PATH", () => {
    const exists = (file) => file === "/usr/bin/vim" || file === "/opt/homebrew/bin/nano";
    expect(
      editorCommandAvailable("vim", { pathEnv: "/usr/bin:/bin", exists, delimiter: ":" }),
    ).toBe(true);
    expect(
      editorCommandAvailable("code --wait", { pathEnv: "/usr/bin:/bin", exists, delimiter: ":" }),
    ).toBe(false);
    expect(
      editorCommandAvailable("/usr/bin/vim", { pathEnv: "", exists, delimiter: ":" }),
    ).toBe(true);
  });
});

describe("release pull request", () => {
  const own = { number: 7, state: "OPEN", baseRefName: "main", isCrossRepository: false };

  it("starts, or carries on from where an earlier run stopped", () => {
    expect(releaseBranch("0.7.0")).toBe("release/v0.7.0");
    expect(releaseProgress({}).step).toBe("start");
    expect(releaseProgress({ remoteBranch: true }).step).toBe("open");
    expect(releaseProgress({ remoteBranch: true, pullRequests: [own] })).toEqual({ step: "merge", pr: own });
    const merged = { ...own, state: "MERGED" };
    expect(releaseProgress({ pullRequests: [merged] })).toEqual({ step: "tag", pr: merged });
  });

  it("never picks up a pull request from a fork, or one into another branch", () => {
    for (const state of ["OPEN", "MERGED"]) {
      expect(releaseProgress({ pullRequests: [{ ...own, state, isCrossRepository: true }] }).step).toBe("start");
      expect(releaseProgress({ pullRequests: [{ ...own, state, baseRefName: "other" }] }).step).toBe("start");
    }
  });

  it("asks about a branch it can't carry on from", () => {
    const closed = { ...own, state: "CLOSED" };
    expect(releaseProgress({ remoteBranch: true, pullRequests: [closed] })).toEqual({ step: "leftover", where: "origin" });
    expect(releaseProgress({ localBranch: true })).toEqual({ step: "leftover", where: "local" });
  });

  const check = (name, bucket, workflow = "CI") => ({ name, bucket, workflow });
  const passed = [check("Rust tests (Linux)", "pass"), check("Rust and frontend (macOS)", "skipping", "macOS checks")];

  it("merges once CI has passed", () => {
    expect(mergeDecision({ all: passed, mergeState: "CLEAN" }).action).toBe("merge");
  });

  it("waits for CI to start, to finish, and for GitHub to allow the merge", () => {
    expect(mergeDecision({ mergeState: "CLEAN" }).reason).toBe("not-started");
    expect(mergeDecision({ all: [check("Vercel", "pass", "")], mergeState: "CLEAN" }).reason).toBe("not-started");
    expect(mergeDecision({ all: [...passed, check("Lint", "pending")], mergeState: "UNSTABLE" })).toEqual({
      action: "wait",
      reason: "running",
      names: ["Lint"],
    });
    expect(mergeDecision({ all: passed, required: [passed[0]], mergeState: "BLOCKED" }).reason).toBe("blocked");
    expect(mergeDecision({ all: passed }).reason).toBe("unknown");
  });

  it("stops on a failed check, but only a required one when some are required", () => {
    const all = [...passed, check("Vercel", "fail", "")];
    expect(mergeDecision({ all, mergeState: "UNSTABLE" })).toEqual({ action: "stop", reason: "failed", names: ["Vercel"] });
    expect(mergeDecision({ all, required: [passed[0]], mergeState: "UNSTABLE" }).action).toBe("merge");
    expect(mergeDecision({ all, required: [check("Lint", "cancel")], mergeState: "BLOCKED" }).names).toEqual(["Lint"]);
  });

  it("stops when the pull request conflicts with main or must be updated", () => {
    expect(mergeDecision({ all: passed, mergeState: "DIRTY" }).reason).toBe("conflict");
    expect(mergeDecision({ all: passed, mergeState: "BEHIND" }).reason).toBe("behind");
  });

  it("leaves release pull requests out of the drafted notes", () => {
    expect(
      draftChangelogNotes({ pullRequests: [{ number: 1, title: "Release 0.6.0" }, { number: 2, title: "Release notes in the app" }] }),
    ).toBe("- Release notes in the app (#2)");
  });
});

describe("release assets and workflow failures", () => {
  it("lists missing draft assets", () => {
    expect(
      missingReleaseAssets([
        "Outrein.dmg",
        "outrein-cli-macos-universal.tar.gz",
        "SHA256SUMS.txt",
      ]),
    ).toEqual(["Outrein.app.tar.gz", "Outrein.app.tar.gz.sig", "latest.json"]);
  });

  it("names the failing workflow step", () => {
    expect(
      findFailedStep([
        {
          name: "Build universal app",
          conclusion: "failure",
          url: "https://example.test/job",
          steps: [
            { name: "Collect assets", conclusion: "success" },
            { name: "Build (signed and notarized)", conclusion: "failure" },
          ],
        },
      ]),
    ).toEqual({
      job: "Build universal app",
      step: "Build (signed and notarized)",
      url: "https://example.test/job",
    });
  });
});
