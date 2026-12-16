# Plan: plugins

Let people add whole capabilities to OpenHarness by installing one folder: a set of tools (MCP servers), skills and slash commands, helper agents and hooks, the way Claude Code, VS Code and Copilot plugins work today. A person pastes `owner/repo` or picks a folder, sees exactly what the plugin brings and what it will run, ticks what they want, and it works in the next message.

Nothing here is built yet. As with earlier plans, merging this doc is the go-ahead for PR 1.

## 1. The idea in one line

Don't invent a plugin format. Read the ones that already exist.

During 2026 the agent tools converged. A plugin is a folder with a `plugin.json` and a fixed layout (`skills/`, `commands/`, `agents/`, `hooks/hooks.json`, `.mcp.json`). Claude Code reads `.claude-plugin/plugin.json`. VS Code and Copilot read that same Claude layout, plus **Agent Plugins 1.0**, an open format (root `plugin.json`, `skills/`, `mcp.json`) that VS Code, Cursor, Codex, ChatGPT and Kiro load. In Agent Plugins 1.0 only skills and MCP servers are portable; each client keeps its own extras under a namespaced `extensions` key.

So OpenHarness becomes one more client of those formats. Thousands of existing plugins then install unchanged, and our own extras (UI panels, later) go under `extensions."dev.openharness"`, where other clients ignore them.

This is the same bet as MCP in PR #4: join the ecosystem rather than build a walled garden. It is also how skill packs (PR #66) already work, since `gstack` and `pstack` are Claude/Cursor plugins underneath.

## 2. What we have to build on

Most of the pieces exist. What's missing is the bundle around them: one place that installs, switches on and off, configures, updates and removes them together.

| Plugin piece | Already in OpenHarness | Gap |
|---|---|---|
| MCP servers | `mcp.rs` on `rmcp` 3: stdio and streamable HTTP, `mcpServers` JSON import, workspace root advertised, stderr kept for debugging, servers in the `mcp_servers` table. Tools exposed as `<server>__<tool>`, default permission Ask | No owner (a server can't belong to a plugin), no `${…}` substitution, auth tokens sit in SQLite in plain text |
| Skills and slash commands | `skills.rs` reads `SKILL.md` from the library, the workspace (`.openharness/`, `.agents/`, `.claude/skills`) and packs. `skillpacks.rs` installs a GitHub repo or subfolder at a pinned commit, reads `plugin.json` / `.claude-plugin/plugin.json` for the name, imports `commands/*.md` as slash-only skills, maps Claude tool names (`Bash` → `run_shell` …) | Only text comes along. `agents/`, hooks and MCP servers in the same repo are counted and dropped |
| Helper agents | `subagent.rs`: `SubagentDef { name, description, instructions, model: ""/fast/heavy, tools }`, the `delegate` tool | Defined only in Settings. No reader for Claude-style `agents/*.md` |
| Hooks | `hooks.rs`: `turnStart`, `preToolUse`, `postToolUse`, `turnStop`; JSON on stdin; allow / ask / deny / new arguments / context on stdout; exit 2 denies; strictest wins with command rules | Our own JSON shape and event names. Claude's `hooks/hooks.json` uses other names and another output shape |
| Sandboxed HTML | `ArtifactPanel.tsx` renders HTML in a `sandbox="allow-scripts"` iframe with an injected no-network CSP | No bridge back to the app, which a plugin panel would need |
| Permissions | Allow / Ask / Deny per tool, approval cards, command rules, Seatbelt for `run_shell`, folder grants (`folders.rs`) | MCP stdio servers and hooks run outside Seatbelt, as programs the person started |
| Install plumbing | `skillpacks.rs`: GitHub API commit lookup, codeload tarball (`flate2` + `tar`), staging folder, preview before install, update check by commit | Text only by design (binaries, symlinks and files over 512 KB are dropped) |
| Settings storage | JSON in the `settings` table (hooks, subagents, web search…), so most features ship with no migration | No Keychain use anywhere yet |

## 3. What a plugin is, here

One folder, found in one of three layouts, checked in this order:

1. `plugin.json` at the root with an Agent Plugins `$schema`: Agent Plugins 1.0.
2. `.claude-plugin/plugin.json`: Claude Code format (also what VS Code calls "Claude format").
3. `.plugin/plugin.json`: the older OpenPlugin layout, read the same way.

A folder with no manifest but a standard layout (`skills/`, `commands/`, `.mcp.json`…) still loads, named after its folder, as Claude Code does.

How each component maps onto what we have:

| Component | Where it's found | Becomes | Notes |
|---|---|---|---|
| Skills | `skills/*/SKILL.md`, manifest `skills` | Skills from a new source, `plugin`, named `<plugin>:<skill>` | Same loader and compat notes as packs. Start **manual** (slash only), like pack skills, so a big plugin costs a small model nothing until the person lets the model pick |
| Slash commands | `commands/*.md`, manifest `commands` map | Slash-only skills, `/plugin:name` | Already done in `skillpacks.rs`; `$ARGUMENTS` replaced |
| MCP servers | `.mcp.json` / `mcp.json`, manifest `mcpServers` | Servers in `McpManager`, owned by the plugin, not rows in `mcp_servers` | Substitute `${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}`, `${CLAUDE_PROJECT_DIR}` and `${user_config.KEY}`, and export the same names, plus `OPENHARNESS_PLUGIN_ROOT`, to the process. Tool names `<plugin>-<server>__<tool>`, trimmed to 64 characters |
| Helper agents | `agents/*.md`, manifest `agents` | `SubagentDef`s named `<plugin>:<agent>` | Front matter `tools` mapped through the same tool table; `model: haiku` → `fast`, `sonnet`/`opus` → `heavy`, `inherit` or unset → chat model. Only offered when Subagents are on |
| Hooks | `hooks/hooks.json`, manifest `hooks` | Hooks owned by the plugin, through an adapter (see §5) | Off until the person turns them on separately |
| Settings it asks for | manifest `userConfig` | A form in the install dialog, and in the plugin's Configure sheet | `sensitive: true` values go to the macOS Keychain, never SQLite |
| UI panels (ours) | `extensions."dev.openharness".panels` | A side pane, sandboxed iframe | Last phase, optional (§7) |
| Not supported yet | `bin/`, `.lsp.json`, `output-styles/`, `monitors/`, `themes/`, `workflows/`, `channels`, `.mcpb` bundles | Listed in the install dialog as "won't be used here" | Each can come later if a real plugin needs it |

The person never needs to know which format a plugin was written in. The install dialog shows what's in it in our words.

## 4. Installing, updating, removing

**Sources.** The same three ways people already add things:

- **GitHub:** `owner/repo`, `owner/repo@ref`, or a `/tree/<ref>/<path>` URL for a plugin inside a bigger repo. This reuses the `skillpacks.rs` fetcher (commit lookup, codeload tarball, staging), with the text-only filter relaxed for plugins: scripts and small binaries a hook or server needs are kept, but every file that can run is listed in the dialog.
- **Local folder:** for people writing their own plugin. Loaded in place, re-read when it changes, marked "Local" so nothing auto-updates it.
- **Marketplace** (PR 4): a repo with `.claude-plugin/marketplace.json` lists many plugins with their own sources (relative path, `github`, `url`, `git-subdir`). Add the marketplace once, then browse and install by name. `npm` and `archive` sources come later; `command` sources are never supported, because they run a program just to find the plugin.

**Where it lives.** `<data dir>/plugins/<id>/<commit>/` for the files and `<data dir>/plugin-data/<id>/` for `${CLAUDE_PLUGIN_DATA}`, which survives updates. An `install.json` records the source, commit, what was approved and the content hash of everything that runs. The enabled list and per-component switches live in a `plugins` setting (JSON), so no migration is needed.

**Install dialog.** Nothing is installed until the person presses Install. The dialog shows:

1. Name, author, version, source and commit, and the manifest's `homepage` / `repository` links.
2. **What it adds:** skills, commands, agents, tools (with each tool's description once the server has been started in a dry run, see below), hooks.
3. **What it runs**, in plain words and exact text: each MCP server's command line (`npx -y @acme/server`, `uvx acme-mcp`, `node ${root}/server.js`), each HTTP server's URL, each hook's command and the events it fires on. `npx`/`uvx` lines get a note that they download code when they start.
4. **What it asks for:** the `userConfig` form.
5. **What won't work here:** unsupported components, and the skill compat notes we already write.

Each component has a tick box. Skills, commands and agents are ticked by default (text, nothing runs). MCP servers and hooks start unticked, so running code is always a choice the person makes for that item.

**Tools only appear after a dry run.** When the person ticks an MCP server, the app starts it once in a throwaway process, lists its tools and stops it, so the dialog can show what the model will see. That is also the moment a broken server shows its stderr, before install.

**Updates.** "Check for updates" per plugin, and once a day for GitHub and marketplace plugins (off for local ones). If an update changes anything that runs (a server command, a hook, a script it points at, judged by hash), the update waits for the person, with a diff of what changed. Text-only changes (skills, commands, agents) can apply on their own if the person turns that on.

**Disable and remove.** Disabling stops the plugin's servers, and unloads its skills, agents and hooks at the next turn. Removing deletes the install folder; the data folder and Keychain items go too unless the person ticks "Keep its settings and data".

**Headless.** Same verbs as skill packs: `openharness plugins add|list|enable|disable|configure|update|remove|validate`, with `--dry-run` and `--only`. `validate <folder>` is the author's check, matching `claude plugin validate` on the parts we read.

## 5. Running other agents' hooks

Claude-format hooks look like ours but differ in names and output, so plugin hooks go through an adapter instead of changing `hooks.rs`'s own format.

| Claude event | Ours | |
|---|---|---|
| `PreToolUse` | `preToolUse` | |
| `PostToolUse` | `postToolUse` | |
| `UserPromptSubmit` | `turnStart` | |
| `Stop` | `turnStop` | |
| `SessionStart`, `SubagentStop`, `PreCompact`, `Notification`, `SessionEnd` and others | none yet | Shown as "won't run here". `SessionStart` is the likeliest to add next, on a chat's first turn |

The adapter:

- **Matchers** use Claude tool names (`Bash`, `Write|Edit`). They are mapped through the same table as skills (`Bash` → `run_shell`, `Edit` → `search_replace` …). MCP matchers (`mcp__server__tool`) map to our `<plugin>-<server>__tool` names.
- **Input:** the hook gets Claude's stdin shape (`hook_event_name`, `tool_name` in Claude's naming, `tool_input`, `cwd`, `session_id` as the chat id), so existing scripts work.
- **Output:** exit 2 denies, as today. JSON `hookSpecificOutput.permissionDecision` (`allow` / `deny` / `ask`), `decision: "block"`, `reason`, `additionalContext` and `updatedInput` map onto our `HookReply`.
- **Environment:** `CLAUDE_PLUGIN_ROOT`, `CLAUDE_PLUGIN_DATA`, `CLAUDE_PROJECT_DIR` and `CLAUDE_PLUGIN_OPTION_<KEY>` are set.
- **Order:** plugin hooks run after the person's own hooks for the same event, and the strictest answer still wins. Each run shows in the trace with the plugin's name, so "why was this denied" always has an answer.

## 6. Permissions and trust

A plugin is someone else's code and instructions. The rule is the same as everywhere else in the app: the person sees what will happen before it happens, and can stop it.

- **Judged from the contents, not the manifest's claims.** "Runs programs" in the dialog is computed from the server and hook commands we found, not from a field the author filled in. Agent Plugins' `network.hosts` and similar fields are shown as the author's statement, labelled as such.
- **Every plugin tool goes through the normal chain:** profile allow-list → hooks → command rules → tool setting. Plugin tools default to **Ask**, like any MCP tool today. A plugin cannot mark its own tools Allow; only the person can, per tool, from the approval card or Settings.
- **Plugin skills can't grant tools.** Claude's `allowed-tools` front matter is shown, not honoured, as with packs today.
- **Secrets in the Keychain.** `sensitive` config values are stored with the `keyring` crate (Apple Keychain backend) under `dev.openharness.plugin.<id>`, and passed to servers through `env` or headers at launch. They never reach the model, the trace, transcripts or exports. The same store can then take the existing MCP `auth_token`s out of SQLite.
- **Sandboxing servers (proposed, opt-out).** Today MCP servers run outside Seatbelt. For plugin stdio servers we can reuse the `run_shell` profile: read anywhere except protected paths, write only to the plugin's data folder, the chat's workspace and package caches (`folders::package_caches`), network on. Some servers will need more; the plugin's page gets a "Run without sandbox" switch, with the reason it failed. Open question 2.
- **Updates that change code wait for the person** (§4).
- **One-click off.** Every plugin, and every component in it, has a switch on the Plugins page, and ⌘K "Disable plugin…" works from anywhere.

## 7. UI panels (last, optional)

VS Code's webviews are what make its extensions feel built in, and they are the riskiest part. If we do them:

- Declared under `extensions."dev.openharness".panels`: `{ id, title, entry: "./panel/index.html", where: "pane" | "settings" }`.
- Rendered like artifacts today: `sandbox="allow-scripts"` iframe, no same-origin, injected CSP with no network, files served only from the plugin's folder.
- A small `postMessage` bridge, checked on the app side: read the theme tokens, call **this plugin's own** MCP tools (through the normal permission chain), put text in the composer, and read the current chat's workspace path. Nothing else: no file access, no other plugins' tools, no settings.
- The panel loads only after the person opens it, never at startup.

This is the part that most needs a real use case first. If Michael has one in mind, it shapes the bridge; otherwise it waits.

## 8. Fit for small local models

Plugins written for Claude assume a frontier model with a big window. OpenHarness runs 9B to 35B models with 8k to 32k windows, so:

- **Cost on the Plugins page.** Each plugin shows its prompt cost in tokens (tool schemas + auto skill descriptions + agent descriptions), from the same counting the context meter (`budget.rs`) uses, and the total against the chat model's window.
- **Manual by default.** Plugin skills start slash-only. Plugin MCP servers can be enabled **per project** (PR 5), so a GitHub plugin's 30 tools don't sit in every chat.
- **A warning, not a wall,** when enabled tools pass about 40 or tool schemas pass 15% of the window, with the plugins that cost most listed first.
- **Bench before and after.** `npm run bench` with and without a plugin gives the honest answer to "does this plugin help my model".

## 9. Build order

Small PRs, each usable on its own. Merging one is the go-ahead for the next, as before.

**PR 1: plugin core, with skills, commands and MCP servers.**
- `plugins.rs`: read the three layouts into one `Plugin` struct (components, paths, userConfig, what runs, content hash). Path rules as Claude's: relative, inside the root, no `..`, no symlinks out.
- Install from GitHub (reusing the `skillpacks.rs` fetcher) and from a local folder; `install.json`; `plugins` setting; no migration.
- Skills and commands through `skills.rs` as source `plugin`.
- MCP servers owned by a plugin in `McpManager`, with `${CLAUDE_PLUGIN_ROOT}` / `${CLAUDE_PLUGIN_DATA}` / `${CLAUDE_PROJECT_DIR}` substitution, dry-run tool listing for the dialog, and the new tool names.
- Settings › **Plugins** tab: list, enable switch, per-component switches, Add (GitHub / folder), install dialog, Remove.
- Headless `plugins add|list|enable|disable|remove|validate`.
- Fixtures: one Claude-format plugin and one Agent Plugins 1.0 plugin in `src-tauri/fixtures/plugins/`, plus a test against two real public plugins of each kind, picked in the PR.
- Screenshots in light and dark, as usual.

**PR 2: plugin settings and secrets.** `userConfig` form, `${user_config.KEY}` substitution, Keychain via `keyring`, Configure sheet. Moves MCP `auth_token`s to the Keychain too.

**PR 3: agents and hooks.** `agents/*.md` → subagents. Claude hooks adapter (§5) with its own approval. Trace shows which plugin a hook or agent came from.

**PR 4: marketplaces.** Add a marketplace repo, browse it, install by `name@marketplace`, daily update check, re-approval when what runs changes.

**PR 5: per-project plugins and cost.** Enable a plugin for one project only; token cost per plugin; the 40-tool warning; optional read of a workspace's `.claude/settings.json` `enabledPlugins`, offered as a suggestion card, never auto-enabled.

**PR 6 (optional): UI panels** (§7), once there is a use case.

**Later, if wanted:** fold skill packs into plugins (a pack is a plugin with only skills; existing installs keep working), Seatbelt for plugin servers if not done in PR 1, `.mcpb` bundles as an MCP source, `bin/` on `run_shell`'s PATH, LSP servers, `SessionStart` hooks.

## 10. Open questions for Michael

1. **Where plugins switch on.** Everywhere by default with a per-project override (proposed), or off by default and enabled per project?
2. **Sandbox plugin servers.** Run plugin MCP servers under Seatbelt by default with a per-plugin "Run without sandbox" switch (proposed), or unsandboxed like Claude Code and VS Code?
3. **UI panels.** Do you want them at all, and is there a panel you'd build first?
4. **Skill packs.** Keep them as they are and fold them into plugins later (proposed), or merge them in PR 1?

## Sources

- [Claude Code plugin manifest reference](https://code.claude.com/docs/en/plugins/manifest-reference): `plugin.json` fields, standard layout, `userConfig`, `${CLAUDE_PLUGIN_ROOT}` and friends, path rules.
- [Claude Code marketplace reference](https://code.claude.com/docs/en/plugins/marketplace-reference): `marketplace.json`, plugin source types, commit pinning.
- [VS Code agent plugin authoring reference](https://code.visualstudio.com/docs/agents/reference/agent-plugin-reference): the three manifest layouts VS Code reads, Claude-format support, marketplaces, trust notes.
- [Agent Plugins in VS Code](https://code.visualstudio.com/docs/agent-customization/agent-plugins) and [GitHub changelog: Agent Plugins 1.0](https://github.blog/changelog/2026-08-12-agent-plugins-1-0-in-vs-code-copilot-cli-and-the-copilot-app).
- [Visual Studio Magazine: VS Code agent plugins go cross-client with new open standard](https://visualstudiomagazine.com/articles/2026/08/06/vs-code-agent-plugins-go-cross-client-with-new-open-standard.aspx): Agent Plugins 1.0, portable components, compatible clients.
- [MCP blog: adopting MCPB](https://blog.modelcontextprotocol.io/posts/2025-11-20-adopting-mcpb/): MCP Bundles as a distribution format for local servers.
- [GitHub Docs: plugin and marketplace reference](https://docs.github.com/en/copilot/reference/plugin-and-marketplace-reference).
