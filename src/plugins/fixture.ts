import type { McpServer, MarketEntry, Marketplace, PluginBudget, Skill, PluginConfigField, PluginPreview, PluginServer, PluginSuggestion, PluginView, TriedServer } from "../api";
import panelCss from "../../src-tauri/fixtures/plugins/claude-demo/panel/panel.css?raw";
import panelJs from "../../src-tauri/fixtures/plugins/claude-demo/panel/panel.js?raw";
import panelSvg from "../../src-tauri/fixtures/plugins/claude-demo/panel/clock.svg?raw";

const server = (s: Partial<PluginServer> & { name: string; runs: string }): PluginServer => ({
  command: "",
  args: [],
  env: {},
  url: null,
  headers: {},
  downloads: false,
  needsSettings: [],
  hash: "0",
  ...s,
});

const field = (f: Partial<PluginConfigField> & { key: string; title: string }): PluginConfigField => ({
  kind: "string",
  description: "",
  required: false,
  default: null,
  options: [],
  multiple: false,
  sensitive: false,
  min: null,
  max: null,
  ...f,
});

/** Installed plugins for the Settings › Plugins screenshot and tests. */
export const PLUGINS_PREVIEW: PluginView[] = [
  {
    installed: {
      id: "release-kit",
      name: "Release Kit",
      origin: {
        kind: "github",
        source: { owner: "example", repo: "agent-plugins", gitRef: null, subpath: "plugins/release-kit" },
        url: "https://github.com/example/agent-plugins/tree/main/plugins/release-kit",
        gitRef: "main",
        sha: "4f1c2ab9e0d3",
      },
      installedAt: "2026-12-16T08:00:00Z",
      enabled: true,
      skillsOn: true,
      servers: [{ name: "changelog", hash: "a" }, { name: "github", hash: "g" }],
      config: { branch: "main", style: "keep-a-changelog" },
      secrets: [],
      agentsOn: true,
      hooks: "h1",
      marketplace: "release-kit@example-plugins",
      scope: { mode: "except", projects: ["pp2"] },
    },
    cost: { tools: 3, toolTokens: 1460, skills: 0, skillTokens: 0, agents: 1, agentTokens: 38, total: 1498 },
    plugin: {
      name: "release-kit",
      displayName: "Release Kit",
      version: "1.4.0",
      description: "Changelogs, release notes and version bumps, with a server that reads your git history.",
      author: "Example Tools",
      homepage: null,
      repository: null,
      format: "claude",
      skills: [
        { name: "release-notes", description: "Write release notes from merged PRs", path: "skills/release-notes", kind: "skill", slashOnly: false, notes: [] },
        { name: "bump", description: "Bump the version everywhere", path: "commands/bump.md", kind: "command", slashOnly: true, notes: [] },
        { name: "changelog", description: "Update CHANGELOG.md", path: "commands/changelog.md", kind: "command", slashOnly: true, notes: [] },
      ],
      servers: [],
      userConfig: [
        field({ key: "branch", title: "Release branch", description: "Where releases are cut from.", default: "main" }),
        field({ key: "style", title: "Changelog style", options: ["keep-a-changelog", "conventional", "plain"], default: "keep-a-changelog" }),
        field({ key: "github_token", title: "GitHub token", description: "Reads pull requests.", sensitive: true, required: true }),
      ],
      agents: [
        {
          name: "changelog-writer",
          description: "Drafts a changelog entry from commits",
          path: "agents/changelog-writer.md",
          model: "haiku",
          tools: ["Read", "Bash"],
          notes: [],
        },
      ],
      hooks: [
        {
          event: "PreToolUse",
          runsOn: "preToolUse",
          matcher: "Bash",
          command: "${CLAUDE_PLUGIN_ROOT}/hooks/no-force-push.sh",
          timeoutSecs: 10,
        },
      ],
      hooksHash: "h1",
      unsupported: [],
      problems: [],
    },
    error: null,
    hooksOn: true,
    hooksChanged: false,
    update: "9c1e44b",
    servers: [
      {
        ...server({ name: "changelog", command: "node", runs: "node ~/Library/Application Support/dev.openharness.app/plugins/release-kit/files/server/index.js" }),
        on: true,
        changed: false,
        status: { state: "running", serverName: "changelog", protocolVersion: "2025-11-25", toolCount: 3 },
        stderr: [],
        tools: ["list_tags", "commits_since", "pull_requests_since"],
        missing: [],
      },
      {
        ...server({
          name: "github",
          url: "https://api.githubcopilot.com/mcp/",
          runs: "https://api.githubcopilot.com/mcp/",
          needsSettings: ["github_token"],
        }),
        on: true,
        changed: false,
        status: { state: "stopped" },
        stderr: [],
        tools: [],
        missing: ["github_token"],
      },
    ],
  },
  {
    installed: {
      id: "web-research",
      name: "Web Research",
      origin: { kind: "local", path: "/Users/you/code/web-research" },
      installedAt: "2026-12-16T09:00:00Z",
      enabled: true,
      skillsOn: true,
      servers: [{ name: "fetch", hash: "old" }],
      config: {},
      secrets: [],
      agentsOn: true,
      hooks: null,
      scope: { mode: "only", projects: ["pp2"] },
    },
    cost: { tools: 0, toolTokens: 0, skills: 1, skillTokens: 12, agents: 0, agentTokens: 0, total: 12 },
    plugin: {
      name: "web-research",
      displayName: "Web Research",
      version: "0.3.0",
      description: "Read web pages and cite them.",
      author: null,
      homepage: null,
      repository: null,
      format: "agentPlugins",
      skills: [{ name: "cite", description: "Quote and cite sources", path: "skills/cite", kind: "skill", slashOnly: false, notes: [] }],
      servers: [],
      userConfig: [],
      agents: [],
      hooks: [],
      hooksHash: "",
      unsupported: [],
      problems: [],
    },
    error: null,
    hooksOn: false,
    hooksChanged: false,
    servers: [
      {
        ...server({ name: "fetch", command: "uvx", args: ["mcp-server-fetch"], runs: "uvx mcp-server-fetch", downloads: true }),
        on: false,
        changed: true,
        status: { state: "stopped" },
        stderr: [],
        tools: [],
        missing: [],
      },
    ],
  },
];

/** What the install dialog shows for a Claude Code plugin from GitHub. */
export const PLUGIN_INSTALL_PREVIEW: PluginPreview = {
  staging: "fixture",
  local: null,
  id: "db-tools",
  plugin: {
    name: "db-tools",
    displayName: "Database Tools",
    version: "2.1.0",
    description: "Query and explain your local databases. Skills for schema reviews and migrations.",
    author: "Example Tools",
    homepage: null,
    repository: "https://github.com/example/db-tools",
    format: "claude",
    skills: [
      { name: "schema-review", description: "Review a schema for problems", path: "skills/schema-review", kind: "skill", slashOnly: false, notes: [] },
      {
        name: "migrate",
        description: "Write a migration",
        path: "skills/migrate",
        kind: "skill",
        slashOnly: false,
        notes: ["Written for Claude Code: `Bash` maps to run_shell."],
      },
      { name: "explain", description: "Explain a slow query", path: "commands/explain.md", kind: "command", slashOnly: true, notes: [] },
    ],
    servers: [
      server({ name: "sqlite", command: "node", args: ["${CLAUDE_PLUGIN_ROOT}/servers/sqlite.js"], runs: "node ${CLAUDE_PLUGIN_ROOT}/servers/sqlite.js" }),
      server({ name: "postgres", command: "npx", args: ["-y", "@example/postgres-mcp"], runs: "npx -y @example/postgres-mcp", downloads: true, env: { DATABASE_URL: "${user_config.database_url}" }, needsSettings: ["database_url"] }),
      server({ name: "docs", url: "https://mcp.example.com/db-docs", runs: "https://mcp.example.com/db-docs" }),
    ],
    userConfig: [
      field({
        key: "database_url",
        title: "Database URL",
        description: "postgres://user:password@host/db",
        sensitive: true,
        required: true,
      }),
      field({ key: "read_only", kind: "boolean", title: "Read-only queries", description: "Refuse writes and schema changes.", default: true }),
      field({ key: "row_limit", kind: "number", title: "Row limit", min: 1, max: 10000, default: 200 }),
      field({ key: "sqlite_folder", kind: "directory", title: "SQLite folder", description: "Where your .sqlite files live." }),
    ],
    agents: [
      {
        name: "schema-reviewer",
        description: "Reviews a schema change for locking and data loss",
        path: "agents/schema-reviewer.md",
        model: "sonnet",
        tools: ["Read", "Grep", "mcp__postgres__query"],
        notes: [],
      },
      {
        name: "query-tuner",
        description: "Rewrites a slow query and checks the plan",
        path: "agents/query-tuner.md",
        model: "",
        tools: [],
        notes: [],
      },
    ],
    hooks: [
      {
        event: "PreToolUse",
        runsOn: "preToolUse",
        matcher: "Bash",
        command: "${CLAUDE_PLUGIN_ROOT}/hooks/block-drop-table.sh",
        timeoutSecs: 10,
      },
      {
        event: "PostToolUse",
        runsOn: "postToolUse",
        matcher: "Write|Edit",
        command: "npx prettier --write \"$CLAUDE_PROJECT_DIR\"/migrations",
        timeoutSecs: 30,
      },
      { event: "SessionStart", runsOn: null, matcher: "", command: "${CLAUDE_PLUGIN_ROOT}/hooks/hello.sh", timeoutSecs: 30 },
    ],
    hooksHash: "abc",
    unsupported: ["hooks on SessionStart"],
    problems: [],
  },
  url: "https://github.com/example/db-tools",
  source: { owner: "example", repo: "db-tools", gitRef: null, subpath: "" },
  gitRef: "main",
  sha: "9b2e71d04c55",
  skipped: ["assets/demo.gif (binary)"],
  updateOf: null,
  serversOn: ["sqlite", "postgres"],
  hooksOn: false,
  conflict: null,
  savedConfig: {},
  savedSecrets: [],
};

export const PLUGIN_TRIED: Record<string, TriedServer> = {
  sqlite: { tools: [{ name: "query", description: "" }, { name: "tables", description: "" }, { name: "explain", description: "" }], error: null, stderr: [] },
};

/** Marketplaces for the Settings › Plugins screenshot and tests. */
export const MARKETS_PREVIEW: Marketplace[] = [
  {
    name: "example-plugins",
    description: "Plugins for release work, databases and docs",
    owner: "Example Tools",
    origin: {
      kind: "github",
      source: { owner: "example", repo: "agent-plugins", gitRef: null, subpath: "" },
      gitRef: "main",
      sha: "4f1c2ab9e0d3",
      path: ".claude-plugin/marketplace.json",
    },
    input: "example/agent-plugins",
    addedAt: "2026-12-16T08:00:00Z",
    refreshedAt: new Date(Date.now() - 3 * 3_600_000).toISOString(),
    pluginRoot: "",
    plugins: [
      {
        name: "release-kit",
        kinds: ["connector", "skills", "agents", "hooks"],
        displayName: "Release Kit",
        description: "Changelogs, release notes and version bumps.",
        version: "1.4.0",
        category: "development",
        tags: ["git"],
        author: "Example Tools",
        homepage: null,
        source: "./plugins/release-kit",
        from: "./plugins/release-kit",
        whyNot: null,
      },
      {
        name: "db-tools",
        kinds: ["connector"],
        displayName: "Database Tools",
        description: "Query and explain your local databases.",
        version: "2.1.0",
        category: "database",
        tags: ["sql", "postgres"],
        author: "Example Tools",
        homepage: null,
        source: { source: "github", repo: "example/db-tools" },
        from: "github: example/db-tools",
        whyNot: null,
      },
      {
        name: "docs-search",
        kinds: ["connector", "skills"],
        displayName: null,
        description: "Search your team's docs from chat.",
        version: null,
        category: "productivity",
        tags: [],
        author: null,
        homepage: null,
        source: { source: "git-subdir", url: "https://github.com/example/mono.git", path: "plugins/docs" },
        from: "git-subdir: https://github.com/example/mono.git · plugins/docs",
        whyNot: null,
      },
      {
        name: "ide-bridge",
        kinds: ["connector"],
        displayName: "IDE Bridge",
        description: "Rendered by your IDE for its toolchain.",
        version: null,
        category: "development",
        tags: [],
        author: null,
        homepage: null,
        source: { source: "command", command: "ide claude-plugin-path" },
        from: "command: ide claude-plugin-path",
        whyNot: "it runs a program on your Mac to find the plugin, which this app never does",
      },
      {
        name: "slack-notes",
        kinds: ["skills"],
        displayName: "Slack Notes",
        description: "Summarize channels into notes.",
        version: "0.2.0",
        category: "productivity",
        tags: [],
        author: null,
        homepage: null,
        source: { source: "npm", package: "@example/slack-notes" },
        from: "npm: @example/slack-notes",
        whyNot: "npm packages can't be installed here yet",
      },
    ],
    problems: [],
  },
];

/** Projects the "where" control names. */
export const PLUGIN_PROJECTS = [
  { id: "pp1", name: "Garden" },
  { id: "pp2", name: "Breakout game" },
];

/** Chats outside a project, with a heavy GitHub plugin on everywhere. */
export const PLUGIN_BUDGET: PluginBudget = {
  project: null,
  window: 8192,
  tools: 47,
  pluginTools: 31,
  pluginTokens: 6210,
  plugins: [
    {
      id: "github",
      name: "GitHub",
      cost: { tools: 28, toolTokens: 4700, skills: 0, skillTokens: 0, agents: 0, agentTokens: 0, total: 4700 },
    },
    { id: "release-kit", name: "Release Kit", cost: PLUGINS_PREVIEW[0].cost! },
  ],
  warning: "47 tools in every request. Past about 40, local models start to pick the wrong one.",
};

/** The Garden project page: one plugin on, one off, and the folder asking for two. */
export const PROJECT_PLUGINS = {
  plugins: PLUGINS_PREVIEW,
  budget: {
    project: "pp1",
    window: 16384,
    tools: 19,
    pluginTools: 3,
    pluginTokens: 1498,
    plugins: [{ id: "release-kit", name: "Release Kit", cost: PLUGINS_PREVIEW[0].cost! }],
    warning: null,
  } satisfies PluginBudget,
  suggestions: [
    {
      key: "commit-commands@claude-plugins-official",
      name: "commit-commands",
      marketplace: "claude-plugins-official",
      installed: null,
      onHere: false,
      marketKnown: true,
      marketSource: null,
    },
    {
      key: "garden-tools@acme",
      name: "garden-tools",
      marketplace: "acme",
      installed: null,
      onHere: false,
      marketKnown: false,
      marketSource: "acme/agent-plugins",
    },
    {
      key: "web-research",
      name: "web-research",
      marketplace: null,
      installed: "web-research",
      onHere: false,
      marketKnown: false,
      marketSource: null,
    },
  ] satisfies PluginSuggestion[],
};


/** The demo plugin's Clock panel, folded together the way plugins.rs panel_html does it. */
export const PANEL_HTML = `<!doctype html><html><head><meta charset="utf-8"><style>${panelCss}</style></head><body>
<header><img src="data:image/svg+xml;base64,${btoa(panelSvg)}" alt="" width="20" height="20"> <h1>Clock</h1></header>
<p class="time" id="time">Press Ask the server.</p><p class="hint" id="where"></p>
<div class="row"><button id="ask">Ask the server</button><button id="insert" disabled>Put in message</button></div>
<p class="error" id="error" hidden></p><script>${panelJs}</script></body></html>`;

export const PANEL_ENTRY = { plugin: "claude-demo", pluginName: "Claude Demo", id: "clock", title: "Clock", entry: "panel/index.html" };

const official = (name: string, description: string, category: string, kinds: string[] = []): MarketEntry => ({
  name,
  displayName: null,
  description,
  version: null,
  category,
  tags: [],
  author: "Anthropic",
  homepage: null,
  source: `./plugins/${name}`,
  from: `./plugins/${name}`,
  whyNot: null,
  kinds,
});

/** Two marketplaces, the second shaped like Anthropic's official one. */
export const MARKETS_HUB: Marketplace[] = [
  ...MARKETS_PREVIEW,
  {
    ...MARKETS_PREVIEW[0],
    name: "claude-plugins-official",
    description: "Plugins reviewed by Anthropic",
    owner: "Anthropic",
    input: "anthropics/claude-plugins-official",
    origin: { kind: "github", source: { owner: "anthropics", repo: "claude-plugins-official", gitRef: null, subpath: "" }, gitRef: "main", sha: "7d2e91c0ab44", path: ".claude-plugin/marketplace.json" },
    plugins: [
      official("code-review", "Reviews a change with several agents and scores each finding", "development", ["skills", "agents"]),
      official("hookify", "Turn rules you write in plain words into hooks", "productivity", ["skills", "agents", "hooks"]),
      official("commit-commands", "Commit, push and open a pull request in one command", "productivity", ["skills"]),
      official("feature-dev", "A guided workflow for building a feature end to end", "development", ["skills", "agents"]),
      official("security-guidance", "Warns about risky patterns while files are edited", "security", ["hooks"]),
      official("agent-sdk-dev", "Start and check projects built on the Agent SDK", "development", ["skills", "agents"]),
      official("pr-review-toolkit", "Agents for comments, tests, types and error handling in a PR", "development", ["agents"]),
      official("explanatory-output-style", "Explains why, as it works", "learning", ["hooks"]),
    ],
    problems: [],
  },
];

/** Connectors you added yourself, for the hub's Connectors tab. */
export const SERVERS_PREVIEW: McpServer[] = [
  { id: "s1", name: "filesystem", command: "npx", args: ["-y", "@modelcontextprotocol/server-filesystem"], env: {}, enabled: true, status: { state: "running", protocolVersion: "2025-06-18", serverName: "filesystem", toolCount: 11 } },
  { id: "s2", name: "linear", command: "", args: [], env: {}, enabled: true, url: "https://mcp.linear.app/mcp", status: { state: "stopped" } },
];

/** Skills from the library, a pack and a plugin. */
export const SKILLS_PREVIEW: Skill[] = [
  { name: "tdd", description: "Test-driven development", source: "pack", dir: "", files: [], enabled: true, invocation: "manual", pack: "superpowers" },
  { name: "write-like-me", description: "My writing voice", source: "library", dir: "", files: [], enabled: true, invocation: "auto" },
  { name: "release-notes", description: "Release notes from the git log", source: "plugin", dir: "", files: [], enabled: true, invocation: "manual", plugin: "release-kit" },
];
