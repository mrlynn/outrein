# Folders outside the chat

Every chat works in one folder: the workspace folder you chose, or, with none chosen, the chat's own scratch folder. Two guards keep the agent inside it:

- **File tools** (`read_file`, `write_file`, `search_replace`, `list_dir`, `glob`, `grep`) refuse any path that lands outside the folder, whether through `..`, an absolute path, `~/`, or a symlink.
- **Shell commands** (`run_shell`) run under macOS Seatbelt when the shell sandbox is on, which is the default on macOS. A command can read anything, but can write only in the chat's folder, `/tmp`, `$TMPDIR`, `/dev/null` and package-manager caches. A blocked write fails with "Operation not permitted".

  The caches are `~/.npm`, `~/.node-gyp`, `~/.cache`, `~/.pnpm-store`, `~/.yarn/berry/cache`, `~/.bun/install/cache`, `~/.cargo/registry`, `~/.cargo/git`, `~/go/pkg/mod`, `~/.gradle/caches`, `~/.m2/repository`, `~/Library/pnpm`, and the pnpm, Yarn, node-gyp, Playwright, Cypress, pip, Poetry, Go build, Deno and TypeScript folders in `~/Library/Caches`. Without them `npm ci` or `cargo build` fails in any sandboxed folder. None holds credentials: `~/.npmrc`, `~/.cargo/bin` and `~/.config` stay closed.

Those guards stay. What changed is what happens when a tool hits them.

![A folder ask for mkdir -p ~/code/breakout](screenshots/folder-ask.png)

## The folder card

When a tool call is allowed but needs a folder outside the chat's own, the call pauses and the card asks for that folder:

| Button | What it does |
| --- | --- |
| **Allow for this chat** (Return) | The folder stays open for the rest of this chat. |
| **Always allow** | The folder opens in every chat. It is listed in Settings › Tools. |
| **Allow once** | Only this call gets the folder. |
| **Deny** (Esc) | The call fails, and the model is told not to retry it. |

It asks in two cases:

1. **A file tool names a path outside the chat's folder**, such as `write_file` with `~/code/breakout/index.html`. The card asks before the call runs.
2. **The sandbox blocks a shell command's write.** The harness looks for every path in the command (tokens that start with `/`, `~` or `$HOME`, or climb out with `..`), and one card asks for all the folders outside the allowed ones. Nested folders collapse into the outer one. If you allow them, **the command runs again from the start** with those folders writable. If the rerun is blocked again on a folder the command names, you are asked again (at most three times in all). The model sees every result.

The folder asked for is the one the work is about: an existing folder itself, a file's folder, or, for a path that doesn't exist yet, the first missing folder on the way to it. So `mkdir -p ~/code/breakout/src` asks for `~/code/breakout`, not all of `~/code`. A node install that runs `tar -xzf node.tar.gz -C ~/.local && mv ~/.local/node-v22.14.0-darwin-arm64 ~/.local/node` asks once, for `~/.local`.

The command card's banner names the extra folders the sandbox lets it write, such as "writes only in the workspace, ~/.local, /tmp, and /dev/null".

The model's system prompt lists the chat's extra folders and says that trying a path in another folder is fine, because you will be asked. It should no longer answer "my sandbox prevents that" without trying.

## Managing folders

- **In the chat:** once a chat has extra folders, a **+N folders** chip appears next to the folder chip. Its menu can **Make It This Chat's Folder** (the folder becomes the chat's workspace, created if needed; this is the "make ~/code/breakout, then work there" path), or **Stop Allowing** it. **Allow Another Folder…** is in the folder, scratch and +N menus.
- **In Settings › Tools › Folders outside the chat:** add or remove folders that every chat may use.

![Settings › Tools › Folders outside the chat](screenshots/folders-settings.png)

## What can never be allowed

Asking for these, or for anything inside them, fails straight away, with no card, and the model is told why. A folder that only *holds* one of them can be allowed: `~/.local` can be, and `~/.local/bin` inside it stays closed.

- `/` and your home folder itself (and its parents, and other users' home folders)
- System folders: `/System`, `/usr`, `/bin`, `/sbin`, `/etc`, `/var`, `/private` (except the temp folders), `/Library`, `/Applications`, `/opt`
- `~/Library`, `~/.ssh`, `~/.gnupg`, `~/.aws`, `~/.azure`, `~/.kube`, `~/.docker`, `~/.config`, `~/.local/bin`, `~/.cargo/bin`, `~/.netrc`, `~/.npmrc`, `~/.pypirc`, `~/.git-credentials`, `~/.gitconfig`
- Shell startup files: `~/.zshrc`, `~/.zprofile`, `~/.zshenv`, `~/.zlogin`, `~/.bashrc`, `~/.bash_profile`, `~/.profile`
- OpenHarness's own data folder, where its settings and permissions live

The Seatbelt profile ends with a deny for every home-folder entry in that list (plus `~/Library/Keychains` and `~/Library/LaunchAgents`), so they stay closed inside an allowed folder, and even when the chat's own folder contains them (for example, if you chose your home folder as a workspace). File tools refuse them the same way. Two kinds of folder are opened again after that deny: the package caches above, and a chat folder that is the app's own goal worktree or scratch folder, which live in the app's data folder under `~/Library/Application Support`.

## Edits outside the chat's folder

`write_file` and `search_replace` in an extra folder are written straight away. Rewind and checkpoints only cover the chat's own folder, so the tool result says the edit can't be undone from the chat. With **Review** on, edits in an extra folder are refused, because review only stages files in the chat's own folder. Make the folder the chat's folder to review edits there.

## Where folder cards never appear

- **Goal mode** keeps its rules: a goal works in its worktree, and a path outside it is refused without asking.
- **Headless runs** (`openharness run`) and the bake-off have nobody to ask, so other folders stay closed. Pass `--add-dir DIR` (repeatable) to open folders up front. See [headless.md](headless.md).
- Subagents ask like the main agent, with the subagent named on the card.

## What this does and does not enforce

- With the shell sandbox **on**, a command can only write in the chat's folder, the allowed folders and the temp folders. It can still **read** anywhere your user can.
- With the shell sandbox **off** (Settings, or any non-macOS system), a shell command can do anything you can. The folder card then only covers the file tools, because the shell never gets blocked.
- Hooks and MCP servers run outside the sandbox, as before.

## Storage

- Chat folders: table `chat_folders` (DB migration v22), removed with the chat.
- Always-allowed folders: the `allowed_dirs` setting, a JSON array of absolute paths.
- A folder that a later rule would refuse is skipped when a chat runs, even if it was saved before.
