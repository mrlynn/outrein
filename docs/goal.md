# Goal mode

Give the agent one objective and a command that proves it is done. It keeps taking turns until that command passes, then hands you a branch to review.

```
/goal Make the CSV importer accept quoted newlines
check: cargo test --manifest-path src-tauri/Cargo.toml && npm test
```

"Done" is never the model's say-so. After every turn Outrein runs the check itself. The goal counts as met only when the check exits 0.

## How a goal runs

1. **Setup.** The Goal dialog shows the folders the goal could work on: the chat's folder, its project's folder, and the other folders the chat may use (or **Other…**). It recommends the one whose code mentions names from the goal (`LEVELS`, `drawBall`, `game.js`) or whose name matches the project, and offers to make that the project's folder when the project points elsewhere. A chat still sitting in an earlier goal's worktree starts the new goal from that goal's original folder. `next lint` is not suggested when the folder has no ESLint config, because it stops to ask how to set ESLint up. The check and setup suggestions come from that folder's own project files, such as `package.json` scripts (`test`, `typecheck`, `lint`, `build`; never `dev` or `start`, which don't finish), and the lockfile picks npm, pnpm, Yarn or Bun. A folder inside a bigger repository keeps its suggestions, and its goal works in the same subfolder of the worktree. In a git repository the goal gets its own worktree on a new `outrein/goal-…` branch, under the app's data folder (`worktrees/`). The chat moves into it. The checkout you started from is not touched until you merge. An optional setup command (such as `npm ci`, since a fresh worktree has no `node_modules`) runs once. If it fails, the goal says why in a sentence (such as which folder a write was refused in) and keeps the command's output behind **Show output**.
2. **Baseline.** The check runs before any work. If it already passes, the goal stops there without changing anything, because a check that passes before any work can't show when the goal is met (a build passes with a runtime error in it). Pick a check that fails now, such as a test that reproduces the problem. Otherwise the first turn sees how it fails.
3. **Plan.** With "Plan first" on, the first turn plans with read-only tools and waits for you to approve, edit or reject the plan, once. Rejecting it stops the goal. Headless goals approve the plan as proposed. Planning gets at most 20 read steps (fewer if the tool step limit is lower); with 3 left the model is reminded, and the last step offers no tools, so it has to answer with a plan. If that reply isn't one, the model is asked once more, for the plan alone. A goal with "Plan first" on doesn't start work without a plan: when a turn ends with none, it plans for one more turn, and then stops as stuck with nothing changed.
4. **Turns.** Each turn is an ordinary agent turn in the chat, so it shows up in Runs with its full trace. After it ends, Outrein commits what changed (`Goal turn 3: …`), runs the check, and writes a progress entry: check result, files changed, commit, tokens, time, and the model's own progress note. The next turn's message carries the check's output and the last few progress entries.
5. **Self-review.** Once the check passes, the goal takes one more turn. The model gets its whole change back and looks for what a check can miss: something the goal asked for that isn't there, ordinary use that no longer works, a test that only passes on this computer, leftovers. It fixes what it finds, and the check runs again. If the review breaks the check, the goal keeps working. It happens once, only with a branch, and only when turns, time and tokens are left. Turn it off with **Review its own change before it finishes** (`--self-review off`). It is no substitute for your own review. Ratchet's goals skip it, because each cycle measures the change itself.
6. **Stop.** The goal stops when:
   - the check passes, and the review below is done (**passed**),
   - it runs out of turns, minutes or tokens (**out of budget**),
   - several turns in a row (3 by default) change no files or leave the check failing exactly the same way (**stuck**),
   - you press Stop or reject the plan (**stopped**),
   - the model errors twice in a row, or setup fails (**failed**).
7. **Review.** You get the diff from where the goal started, the progress log, and each turn's trace. **Merge** merges the branch into the checkout it came from (with a merge commit; it refuses if that checkout has uncommitted changes or is on another branch, and undoes a merge that conflicts; the goal says why, beside its buttons), then removes the worktree and branch. **Discard** deletes both. A goal that stopped can **Continue** with a fresh budget.

## Guard rails

Every goal turn runs unattended under extra command rules, on top of yours:

- **Denied:** `git push`, `git reset --hard`, `git clean`, `git switch`, `git checkout -b`, `git rebase`, `git merge`, `git worktree`, `git branch -d/-D`, `git remote`, `rm -rf`, `sudo`.
- **Allowed without asking:** `cargo`, `npm`, `npx`, `git status/diff/log/show/add/commit`, `ls`, `cat`, `head`, `tail`, `wc`, `grep`, `rg`, and the goal's own check and setup commands, also with `2>&1`. A command may start with `cd` to a folder inside the goal's own folder, such as `cd src-tauri && cargo test`.
- **File edits** (`write_file`, `search_replace`) run without asking, since they stay inside the worktree. A tool you set to Deny stays denied.
- **Everything else set to Ask** is refused by default, and the model is told which part wasn't allowed and to find another way. Turn on "Run other Ask tools" (`--ask allow`) to let them run.

Your own command rules and hooks still apply, and a deny from any of them wins. These are tripwires, not a sandbox: a shell command could still reach outside the worktree, so keep the macOS shell sandbox on unless the check needs it off. The check and setup commands run with the same sandbox setting as the agent's shell.

Per-turn commits use `--no-verify`, so your git hooks don't block a checkpoint. The check command is the gate.

## Working on Outrein itself

Open a chat on your Outrein checkout, then:

```
/goal Add a --json flag to `outrein list` that prints compact JSON
```

with the check `cargo test --manifest-path src-tauri/Cargo.toml && npm test` and the setup `npm ci`. The app you are using is never edited live: the work happens in the goal's worktree, and you merge it when you are happy, then rebuild.

The first `cargo test` in a new worktree compiles everything from scratch, which can take several minutes. The check timeout defaults to 20 minutes.

## Headless

```sh
outrein goal "Make the CSV importer accept quoted newlines" \
  --check "cargo test" --workspace ~/code/project --model ollama::qwen3-coder:30b \
  --max-turns 20 --max-minutes 60 --jsonl
```

Options: `--setup CMD`, `--max-tokens N`, `--stuck-turns N`, `--check-timeout SECS`, `--plan on|off`, `--self-review on|off`, `--ask deny|allow`, `--in-place` (work in the folder itself, no branch, nothing committed), `--resume ID` (continue a goal that stopped), `--profile NAME`, `--no-mcp`.

The result is the goal (status, reason, branch, progress log) plus `diffStat`. The exit code is 0 when the check passed and 3 when it didn't. The branch is left for you; merge it with git, or open the chat in the app and use Merge. `outrein list goals` prints every goal.

While a goal runs in a terminal, its chat in the app follows it. **Stop** there stops it after its current step. Merge, Discard and Continue come back when the command is over. If the goal's folder is removed while it runs, the goal ends as **failed** and says so.
