# Plugins

A plugin is one folder that brings skills, slash commands and MCP servers together. Outrein doesn't have a plugin format of its own. It reads the folders other agents already use:

| Layout | Manifest | Used by |
| --- | --- | --- |
| Claude Code | `.claude-plugin/plugin.json` | Claude Code, VS Code, Copilot |
| Agent Plugins 1.0 | `plugin.json` at the root | VS Code, Cursor, Codex and others |
| OpenPlugin (older) | `.plugin/plugin.json` | older VS Code builds |
| No manifest | `skills/`, `commands/`, `.mcp.json` | anything with that layout |

The plan behind this, and what comes next, is in [plan-plugins.md](plan-plugins.md).

## The Plugins page

Settings › **Plugins** is laid out like Claude's plugin page:

- **Search** filters everything on the page: your plugins, connectors and skills, and the marketplace entries below them.
- **All · Plugins · Connectors · Skills** pick what the page shows. All lists your plugins and your own MCP servers; Connectors adds the servers plugins bring; Skills lists every skill and slash command, with where it came from.
- The **filter** button narrows the marketplace grid to one marketplace or one category.
- **Add** offers a plugin from GitHub or a folder, a marketplace, a connector (opens Servers & Search) or a skill (opens Agent & Tools).
- **Your plugins** is a compact list: name, where it came from, what it brings (skills, agents, hooks, connector), its token cost and a switch. Click a row for its details (servers, hooks, agents, settings, where it's on); the ⋯ menu has Settings, Where it's on, Update and Remove. Past five rows the rest fold into a "… and N more" line with **Show all**.
- Below that, plugins from your marketplaces sit in a two-column grid with what each one brings and who made it. Click one to install it. With no marketplace yet, **Add Anthropic's marketplace** adds `anthropics/claude-plugins-official` in one click.

What an entry brings comes from its catalog entry (`mcpServers`, `skills`, `commands`, `agents`, `hooks`) and, for a marketplace on this Mac, from the plugin folder itself. An entry that only points at a repository shows its category instead.

## What is used today

| In the plugin | Becomes |
| --- | --- |
| `skills/*/SKILL.md`, manifest `skills` | Skills. They start as slash commands only; switch on "Model can pick" in Agent & Tools › Skills |
| `commands/*.md`, manifest `commands` | Slash-only skills. `$ARGUMENTS` is what you type after `/name` |
| `.mcp.json`, `mcp.json`, manifest `mcpServers` | MCP servers (stdio and HTTP). Their tools are named `<plugin>-<server>__<tool>` and ask before each use, like any MCP tool |
| `agents/*.md`, manifest `agents` | Helper agents named `<plugin>:<agent>`, offered to the model through `delegate` when Subagents are on. `tools` is mapped to this app's tools (`Read` → `read_file`, `Bash` → `run_shell`, `mcp__<server>__<tool>` → the plugin's server tool); `model: haiku` uses the assistant's fast model, `sonnet`/`opus` the heavy one, anything else the chat's model |
| `hooks/hooks.json`, manifest `hooks` | Hooks, run through an adapter for Claude Code's format (below). Off until you turn them on |

`${CLAUDE_PLUGIN_ROOT}`, `${CLAUDE_PLUGIN_DATA}` and `${CLAUDE_PROJECT_DIR}` are filled in for servers and skills, and are set in each server's environment (with `OUTREIN_PLUGIN_ROOT` and `OUTREIN_PLUGIN_DATA` as aliases). `${VAR}` and `${VAR:-default}` read your environment. The data folder (`<data dir>/plugin-data/<id>/`) survives updates.

Not used yet, and listed in the install dialog: hooks on other events (such as `SessionStart`), `prompt`/`agent`/`http` hooks, `bin/`, language servers, output styles, themes, monitors, workflows, channels and `.mcpb` bundles.

## Marketplaces

A marketplace is a catalog of plugins: a `.claude-plugin/marketplace.json` in a repository, the format Claude Code, VS Code and Copilot read. Settings › **Plugins** › **Add** › **Marketplace…** (or **Add marketplace…** under Marketplaces), then paste `owner/repo` (for example `anthropics/claude-plugins-official`), a github.com link to the file or its folder, an `https` link to a `marketplace.json`, or a folder on this Mac. **Browse** lists its plugins; **Install…** opens the usual install dialog.

| Plugin source in the catalog | Here |
| --- | --- |
| `./path`, or a bare name under `metadata.pluginRoot` | Installed from the marketplace's repository, at the commit the catalog was read at (or read in place from a local marketplace) |
| `github` (`repo`, `ref`, `sha`) | Installed from GitHub, pinned when the entry pins it |
| `url` and `git-subdir` on github.com | Installed from GitHub (`git-subdir` takes just that folder) |
| other git hosts, `npm`, `archive` | Listed, not installable yet |
| `command` | Never: it runs a program on your Mac just to find the plugin |

A plugin installed from a marketplace remembers `name@marketplace`, and its updates are looked up there, so a new pin or a moved plugin is followed. Removing a marketplace keeps the plugins installed from it.

## Updates

Once a day the app looks for newer commits of every GitHub and marketplace plugin and marks them **Update available**. Nothing installs on its own: **Update…** opens the dialog, where servers and hooks whose commands or scripts changed start off again.

## Outrein's plugin for other assistants

Outrein also makes a small plugin of its own, `outrein-roost`, for Claude Code and Codex. It shows their sessions in Roost, and is added and removed under **Roost** › **Connections**. See [roost.md](roost.md#connections).

## Per project

A plugin is on **everywhere** to start with. The **Where** button on its row (Everywhere, Only in Garden, Everywhere but Breakout…) keeps it to some projects or out of some. A chat outside any project counts as on for *Everywhere* and *Everywhere except*, and off for *Only in*. Where a plugin is off, chats there don't get its tools, skills, commands, helper agents or hooks. Its servers keep running for the places it's on.

Each project page has a **Plugins** card with one switch per plugin for that project. Turning on a plugin that's switched off everywhere enables it for that project only.

### Suggestions from the folder

When a project's folder has a `.claude/settings.json` with `enabledPlugins` (as Claude Code teams commit it), the Plugins card lists those plugins with one button each: **Turn on here** for one you have, **Install…** for one in a marketplace you've added (it installs for this project only), or **Add marketplace** when `extraKnownMarketplaces` says where it lives. Nothing is installed or turned on from the file by itself.

## What plugins cost

Each plugin's row shows about how many tokens it adds to every request where it's on: its tools' definitions, the skills it lists in the system prompt (slash-only skills cost nothing), and its helper agents' descriptions. Estimates use 4 characters a token, and a server's tools count once it's running.

Settings and each project page warn when a request there would carry more than about **40 tools**, or when plugins take more than **15%** of the context window, naming the costliest plugins first. Settings measures chats outside a project against the default window. A project page measures against its model's window.

## Panels

A plugin can add panels: small HTML pages that open beside a chat. They are an Outrein extra, declared in the manifest under `extensions."com.outrein"`:

```json
{
  "name": "claude-demo",
  "extensions": {
    "com.outrein": {
      "panels": [{ "id": "clock", "title": "Clock", "entry": "./panel/index.html" }]
    }
  }
}
```

The panel button above a chat (or ⌘K, *Open Clock Panel*) lists the panels of plugins that are on there. A panel opens in place of the files pane and is read from disk only then.

A panel runs in a sandboxed frame. It has no network, no same-origin access, and no way to load anything. The page's own `<script src>`, `<link rel="stylesheet">` and `<img src>` files from the plugin folder are folded into it when it opens, up to 2 MB. It talks to the app only through `window.outrein`, and the app checks every call:

| Call | What it does |
| --- | --- |
| `theme()` | The app's colours and fonts. They are also set as `--oh-*` CSS variables, and the page gets an `outrein:theme` event when they change. |
| `callTool(name, args)` | Runs one of this plugin's own MCP tools, by its name on the server (`now`). Its setting in Agent & Tools applies. Deny refuses. Ask shows **Allow once / Deny** in the panel. No other plugin's tools and no built-in ones. Resolves to `{ ok, output }`. |
| `insertText(text)` | Puts text in the message box (up to 20,000 characters). It never sends. |
| `workspace()` | The chat's folder path, or `null`. |

Hooks don't run for a panel's tool calls, and nothing a panel does reaches the model unless you send it. `src-tauri/fixtures/plugins/claude-demo/panel/` is a working example.

## Hooks

Plugin hooks are written for Claude Code and run through an adapter, so existing scripts work unchanged:

| Claude event | Runs here |
| --- | --- |
| `PreToolUse` | before a tool call (can allow, ask, deny or change the arguments) |
| `PostToolUse` | after a tool call (can add context or flag the result) |
| `UserPromptSubmit` | when you send a message (can block it or add context) |
| `Stop` | when a turn ends (it can't keep the turn going here) |

- A hook gets Claude's stdin (`hook_event_name`, `tool_name` in Claude's names, `tool_input` with `file_path`, `cwd`, `session_id` = the chat id) and may answer with exit 2, `decision: "block"`, `continue: false`, or `hookSpecificOutput` (`permissionDecision`, `permissionDecisionReason`, `updatedInput`, `additionalContext`).
- Matchers use Claude's tool names (`Bash`, `Write|Edit`, `mcp__server__.*`) and are mapped to this app's tools.
- `CLAUDE_PLUGIN_ROOT`, `CLAUDE_PLUGIN_DATA`, `CLAUDE_PROJECT_DIR` (the chat's folder) and `CLAUDE_PLUGIN_OPTION_<KEY>` for each setting are set.
- They run after your own hooks for the same event; the strictest answer wins. Each run shows in Runs as **Hook · <plugin> · …**.
- Turning hooks on approves the hook list and every script a hook names under `${CLAUDE_PLUGIN_ROOT}`. If either changes, the hooks stop and show **Changed** until you turn them on again.
- The Hooks master switch in Agent & Tools turns plugin hooks off too.

## Settings

A plugin can ask for settings with `userConfig` in its manifest, as in Claude Code:

```json
"userConfig": {
  "api_url":   { "type": "string", "title": "API URL", "default": "https://api.example.com" },
  "api_token": { "type": "string", "title": "API token", "sensitive": true, "required": true },
  "limit":     { "type": "number", "min": 1, "max": 100, "default": 20 }
}
```

Types are `string`, `number`, `boolean`, `directory` and `file`; a string can have `options` and `multiple`. The install dialog shows a form for them, and **Settings…** on the plugin card changes them later (its servers restart with the new values).

- `${user_config.KEY}` is filled in for MCP server commands, arguments, environment, URLs and headers, and for skill text.
- **Sensitive** values go to the macOS Keychain (service `com.outrein.app`), never into the app's files or database. They are masked in the form, never shown again, and never put into skill text: a skill sees `[KEY: kept secret]` instead.
- A server that names a setting with no value doesn't start. Its card says **Needs …** until you fill it in.
- Removing a plugin forgets its secrets, unless you keep its data.

Auth tokens for MCP servers you add in Settings › Servers & Search live in the Keychain too. Tokens saved by older versions move there the first time the list loads.

## Installing

Settings › **Plugins** › **Add** › **Plugin from GitHub or a folder…**, then paste `owner/repo`, a `github.com/…/tree/<branch>/<folder>` link, or choose a folder on this Mac. Or headless:

```sh
outrein plugins add owner/repo --dry-run          # look, install nothing
outrein plugins add owner/repo                    # skills only, no servers
outrein plugins add ~/code/my-plugin --servers db # a local folder, one server on
outrein plugins add ~/code/my-plugin --hooks [--no-agents]
outrein plugins add ~/code/my-plugin --set api_token=… --set limit=50
outrein plugins configure my-plugin               # show settings (secrets by name only)
outrein plugins configure my-plugin limit=10      # change some, keep the rest
outrein plugins list
outrein plugins server my-plugin db off
outrein plugins hooks my-plugin on                # approve and run its hooks
outrein plugins agents my-plugin off
outrein plugins disable my-plugin
outrein plugins update my-plugin
outrein plugins check                             # look for updates now
outrein plugins add owner/repo --project Garden   # on in one project only
outrein plugins scope my-plugin only --project Garden --project Breakout
outrein plugins scope my-plugin except --project Breakout
outrein plugins scope my-plugin everywhere
outrein plugins cost [--project Garden] [--model qwen3:8b]  # tokens and tools per plugin
outrein plugins suggest ~/code/garden [--project Garden]    # what .claude/settings.json asks for
outrein plugins panels [--project Garden]          # panels that are on there
outrein plugins panels --html claude-demo/clock    # the page a panel opens with
outrein plugins marketplace add anthropics/claude-plugins-official
outrein plugins marketplace browse claude-plugins-official
outrein plugins add hookify@claude-plugins-official
outrein plugins marketplace refresh|list|remove …
outrein plugins remove my-plugin [--keep-data]
outrein plugins validate ~/code/my-plugin         # exit 3 on problems
outrein plugins try ~/code/my-plugin db [--set KEY=VALUE]  # start one server, list its tools
```

GitHub plugins are downloaded at one commit into `<data dir>/plugins/<id>/files/`. Only public repositories work. Like skill packs, only text files are kept, so a plugin that ships compiled binaries won't run them; the dialog lists what was left out. A local plugin is read in place, so edits show up after **Reload…**.

## Trust

- Skills, commands and agents are text; nothing runs when they load.
- Hooks start **off**, and are approved as a whole, with the scripts they name.
- Every MCP server starts **off**. The dialog shows exactly what it runs, flags servers that download code when they start (`npx`, `uvx` …), and **Try it** starts one in a throwaway process to list its tools.
- Turning a server on approves what it runs at that moment. If the command, arguments, environment or URL change later (an update, or an edit to a local plugin), the server stays stopped and shows **Changed** until you switch it on again.
- Plugin tools go through the normal permission chain and default to Ask.
- MCP servers run as programs you started, outside the shell sandbox, the same as servers you add in Settings › Servers & Search.
