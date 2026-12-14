# Skill packs

A skill pack is a GitHub repository, or a folder in one, full of skills: folders with a `SKILL.md`, the format Claude Code, Cursor and Codex share. Slash commands in a `commands/*.md` folder (Claude Code's plugin layout) come along too, as slash-only skills.

Packs we checked against:

| Pack | Source to paste | What's in it |
| --- | --- | --- |
| gstack (Garry Tan) | `garrytan/gstack` | 73 skills, among them `/review`, `/qa`, `/ship`, `/office-hours`. Written for Claude Code and its own installer. |
| pstack (Lauren Tan) | `https://github.com/cursor/plugins/tree/main/pstack` | 63 skills, most slash-only (`disable-model-invocation`), such as `/tdd`, `/interrogate`, `/unslop`. |
| Matt Pocock's skills | `mattpocock/skills` | 40 skills in category folders, such as `/code-review`, `/tdd`, `/diagnosing-bugs`. |

## Installing

Settings › Skills › **Add from GitHub…**, or headless:

```sh
openharness skills add garrytan/gstack            # everything
openharness skills add mattpocock/skills --only code-review,tdd
openharness skills add owner/repo --dry-run       # list, install nothing
openharness skills list
openharness skills update garrytan-gstack
openharness skills mode review auto                # let the model pick /review
openharness skills remove garrytan-gstack
```

The app asks GitHub which commit the branch points at, downloads that commit's tarball, and stages it. The dialog lists every skill it found with its size, its files, and notes on what may not work here. **Read** shows any file before you install. Nothing is installed until you press Install, and then only the skills you ticked, into `<data dir>/skillpacks/<owner>-<repo>[-<folder>]/` beside a `pack.json` that records the commit.

Only public repositories work, and GitHub allows 60 unauthenticated API requests an hour (two per lookup).

## Third-party text, nothing runs

- Only text files are kept. Symlinks, binaries and files over 512 KB are left out and listed.
- `node_modules`, `test`, `tests`, `fixtures` and similar folders are never searched for skills.
- Nothing runs when a pack is installed or a skill is loaded. Claude Code runs `` !`command` `` lines as a skill loads; OpenHarness shows them as text.
- Scripts that come with a skill are listed with a warning. The model can only run one with `run_shell`, which follows your tool permissions and the sandbox.

## Auto or slash only

Each skill is **auto** (its name and description go in the system prompt so the model can pick it) or **manual** (only `/name` loads it). Library and project skills start auto. Pack skills start manual, so a 70-skill pack costs a small model nothing until you switch on "Model can pick" for the few you want. A skill whose author set `disable-model-invocation: true` starts manual everywhere.

Name clashes: a project skill beats a library skill, which beats a pack skill, and the pack installed first beats later ones. The install dialog says which one wins and leaves the losing one unticked.

## Skills written for other agents

When a skill was written for Claude Code or Cursor, `load_skill` puts a short note ahead of its instructions:

- Tool names map to ours: `Bash` → `run_shell`, `Read` → `read_file`, `Write` → `write_file`, `Edit` → `search_replace`, `Grep` → `grep`, `Glob` → `glob`, `WebSearch` → `web_search`.
- `AskUserQuestion`: ask in the reply and stop.
- `Agent` / `Task` / sub-agents: use `delegate` if Subagents are on, otherwise do the steps one after another.
- `TodoWrite`: keep a checklist in the reply. `WebFetch`: not available.
- `` !`…` `` lines did not run.
- Paths into the skill's own install folder (`~/.claude/skills/<pack>/<skill>/x.md`, `${CLAUDE_SKILL_DIR}/x.md`) are rewritten to `x.md`, which `load_skill` reads with `file`. Other `~/.claude` paths point at the pack's own installer and are reported as missing.
- `$ARGUMENTS` in a command is replaced by what you typed after `/name`.

## Updating

**Check for update** compares the installed commit with the branch's newest. If they differ, the dialog opens on the new commit: skills you installed stay ticked, new ones are ticked and marked New, ones you left out last time stay unticked.

## Measuring whether a skill helps

The Lab's Skill dial compares a library skill against none on the same probes. For a pack skill, copy its folder into the library (Show library folder) and pick it on the dial. The everyday-task benchmark, once it lands, is the better yardstick: run it once with the pack skill on auto and once with it off, using `--skills on|off` on headless runs.
