# Roost: remembering an allowed command — safety design

Status: **approved by the maintainer on 2027-01-02, for Claude Code only** (see
[#328](https://github.com/mrlynn/outrein/issues/328)). This is the design the
issue asks for before anything is built. It settles the six points the issue
raises, and nothing past Claude Code's exact-command case ships until a design
for that exists too and is approved the same way.

## 1. Who keeps the rule

Claude Code's own settings, not a second permission system in Roost. A rule is
an entry in `permissions.allow` of a `.claude/settings.json` file — the exact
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

Two choices, shown to the person at the moment they click **Always allow**,
never picked for them:

- **This project** (default) — written to the main checkout's
  `.claude/settings.json`, not the git worktree copy a card runs in. Each
  card's copy is deleted once the work is done (`docs/roost.md#starting-claude-code-or-codex`),
  so a rule kept there would quietly vanish with it. Roost resolves the main
  checkout from the copy's `git rev-parse --git-common-dir`, the same way
  `git::info()` already does for `GitInfo::main_root`.
- **Everywhere** — written to the person's own `~/.claude/settings.json`.

There is no session-only scope: that would just be "Allow once" with extra
steps.

## 4. What can never be remembered

Always allow is offered only for a command that:

- already qualifies for today's single-click "Allow once" — so never an
  edit, an MCP tool call, a plan, a sandbox-escape request, an oversized
  command, or one with odd whitespace (the existing `whole()` / `message()`
  filters in `answer.rs`);
- contains no shell chaining, substitution or wildcard: `&`, `;`, `|`, `` ` ``,
  `$(`, `*` (Claude Code reads it as "anything"), or a newline followed by another command. A remembered rule has to
  match one literal command exactly; a rule that could also be satisfied by
  a different, more dangerous command defeats the point of showing the exact
  text;
- does not start with (after trimming leading whitespace) `sudo`, `rm`,
  `git push`, `git reset --hard`, or contain `--force`/`-f` immediately after
  a `git push`. This is a denylist of the clearest cases named in the issue,
  not a claim that every dangerous command is caught — the person still reads
  the exact text before agreeing, every time.

Claude Code's own `permissions.deny` rules are never touched, so whatever the
person has already forbidden there keeps winning, exactly as "Allow once"
already promises it will.

## 5. How it is undone

**Connections** gets a new list, "Always-allowed commands": one row per rule,
with the exact command, the project (or "Everywhere"), and when it was added,
and a **Remove** button. Remove deletes the entry from the settings file
itself — not just a flag on Roost's side — so removing it in Roost actually
revokes it from Claude Code's point of view too.

## 6. What is stored

The rule's real, enforced copy lives in Claude Code's own settings file,
which is outside Roost's database and was already readable by anyone with
access to the project. Roost's own database keeps a second, display-only
record of each rule it added — project path or "everywhere", the command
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
