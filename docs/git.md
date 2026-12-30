# Git practices

Outrein works with git the way Claude Code does: it looks at the status first, works on a branch, makes small commits with clear messages and credit, never forces or skips hooks, never commits secrets, and pushes or opens a pull request only when you ask.

Small local models forget rules and get git flags wrong, so the app does the bookkeeping and enforces the rules in code (`src-tauri/src/gitops.rs`). It is on by default in any chat whose folder is a git repository. Settings › Agent & Tools › Git turns it off or changes it.

## What the agent does without asking

- **Git context every turn.** The system prompt gets the branch, the number of uncommitted files, the last commit and unpushed commits, plus six short rules.
- **Reads the repository** with `git_status`, `git_diff` and `git_log`.
- **Commits on its own branch** with `git_commit`. On an `outrein/…` branch or a thread's worktree it doesn't ask. The app:
  - tidies the message (drops quotes and a pasted `git commit -m`, keeps the subject under 72 characters, capitalises it, drops a trailing full stop),
  - adds the credit line, `Assisted-by: Outrein ({model})` by default,
  - leaves out files that look like secrets, by name (`.env`, `*.pem`, `id_rsa`, `credentials.json`, `.npmrc` …) or by content (private keys, AWS, GitHub, Slack, Google and `sk-` API keys),
  - leaves out edits still waiting for your review,
  - lets hooks run. If one fails, the model is told to fix it, not to skip it.

## What asks first

- **Leaving main.** On the first edit in a chat whose folder is on the default branch (or main/master), a card offers `outrein/<chat title>` or staying. The answer sticks for the chat. Settings can make this automatic or turn it off.
- **Committing straight to main or master.**
- **`git_push`**: current branch only, with `-u` the first time; never forced, never the default branch.
- **`open_pull_request`**: a draft PR through the GitHub CLI (`gh`), offered only when `gh` is installed. The branch must be pushed first.

## Shell guardrails

`run_shell` commands are checked part by part (`&&`, `;`, `|`):

| Command | What happens |
| --- | --- |
| `git commit`, `git push` | Refused, pointing the model to `git_commit` / `git_push` |
| force push or delete of main/master | Always refused |
| other force pushes, remote branch deletes | Ask |
| `reset --hard`, `clean -f`, `branch -D`, `checkout -- …`, `restore`, `rebase`, `stash drop/clear`, `filter-branch`, `--no-verify`, `git config` writes, `git remote add/remove` | Ask, even if shell commands are allowed, and "Always allow" isn't offered |

With the macOS shell sandbox on, commands can't change the repository's own git settings or hooks, because those decide which programs git runs. `git config` and `git remote` still work once you approve them. The agent's file tools can't change these files either.

Headless and goal runs have nobody to ask, so those commands are refused there. Goals keep their own rules and per-turn commits and don't get the git tools.

## Headless

`outrein run --git off` leaves out the tools, the note and the redirects for one run.
