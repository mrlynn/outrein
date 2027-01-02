# Roost: remembering an allowed command — safety design

Status: **approved by the maintainer on 2027-01-02, for Claude Code only** (see
[#328](https://github.com/mrlynn/outrein/issues/328)). This is the design the
issue asks for before anything is built. It settles the six points the issue
raises, and nothing past Claude Code's exact-command case ships until a design
for that exists too and is approved the same way.

## 1. Who keeps the rule

Claude Code's own settings, not a second permission system in Roost. A rule is
an entry in `permissions.allow` of one of its settings files — the exact
place a person's own "always allow" in Claude Code would write to. Roost adds
to that file directly; it does not invent its own enforcement path, and it
never touches `permissions.deny`.

Codex is left out of this design entirely. Codex can already offer to allow
similar commands from then on, and Roost has always ignored that offer
([docs/roost.md](roost.md#answering-codex-from-roost)); this design changes
nothing there. If Codex support is designed later, it gets its own approval,
because Codex's sandbox and trust model (`~/.codex/config.toml`) aren't the
same shape as Claude Code's settings files.

## 2. What a rule covers

The exact command text only — the same string Roost already shows whole
before "Allow once" becomes clickable (`answer.rs::whole()`: Bash only, at
most 1,500 characters and 30 lines, no hidden or unusual blank characters).
No wildcards or patterns in this design. A pattern such as `npm run test:*`
can match a command the person never saw, so it needs its own, separately
approved design if anyone wants it later.

## 3. Where it holds

One project, the one the command was asked in. The rule is written to the main
checkout's `.claude/settings.local.json`, which Claude Code also reads for the
git worktree copies cards run in, and which Roost keeps out of git. A copy does
not read the main checkout's `.claude/settings.json`. Roost resolves the main
checkout from the copy's `git rev-parse --git-common-dir`, the same way
`git::info()` already does for `GitInfo::main_root`.

There is no "Everywhere". The first version had it; the maintainer chose one
project on 2027-01-02. A rule made with it holds until it is removed under
Connections. There is no session-only scope either: that would just be "Allow
once" with extra steps.

## 4. What can be remembered

Only a check that Roost knows, on its own, never a list of bad commands to
refuse: test, lint, type check, format and build commands of npm, pnpm, yarn,
bun, cargo, go, ruff, pytest, mypy and make (`answer.rs::remember_eligible`).
After it may come names and paths inside the project, and a few options that
only narrow the check. Everything else has no **Always allow**, including
a command that asks to leave Claude Code's sandbox, pushes, commits, installs, downloads, scripts run through another program, and
anything joined, redirected, quoted or with a `*`, which Claude Code would read
as "anything".

A known check still runs the project's own files, and Claude Code may have just
changed those. That is the risk that remains.

Claude Code's own `permissions.deny` rules are never touched, so whatever the
person has already forbidden there keeps winning, exactly as "Allow once"
already promises it will.

## 5. How it is undone

**Connections** gets a new list, "Always-allowed commands": one row per rule,
with the exact command, the project (or "Everywhere", for an earlier rule), and when it was added,
and a **Remove** button. Remove deletes the entry from the settings file
itself — not just a flag on Roost's side — so removing it in Roost actually
revokes it from Claude Code's point of view too. When the file can't be
changed, Roost says so and keeps the rule on the list.

## 6. What is stored

The rule's real, enforced copy lives in Claude Code's own settings file,
which is outside Roost's database and was already readable by anyone with
access to the project. Roost's own database keeps a second, display-only
record of each rule it added — project path, the command
text, and when — so the Connections list can be shown without re-reading and
re-parsing every settings file on every visit. That record is a pointer to
what Claude Code already enforces, not a second grant: removing the settings
file entry without going through Roost leaves a stale display row, never a
rule Roost would otherwise have to honor, because Roost never evaluates or
answers against it — it only ever asks Claude Code to add the rule, once.

This changes what `docs/roost.md` currently promises
("there is no 'always allow'", under
[Answering Claude Code from Roost](roost.md#answering-claude-code-from-roost)).
That line, and the docs generally, are updated alongside the implementation,
not left to describe a Roost that no longer exists.

## What stays true

- **Roost never answers by itself.** Always allow is still one click in the
  main window, same as Allow once, gated by the same read-delay and
  fold/"Show all" rules on a card.
- **Your rules still win.** A `permissions.deny` entry in Claude Code's own
  settings is never written or read by this feature, so it keeps forbidding
  what it already forbids.
- **Only a click in the main window can make a rule.** The new Tauri command
  follows the same `window.label() != "main"` guard `roost_answer` already
  uses.
