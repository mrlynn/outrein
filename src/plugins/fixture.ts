import type { PluginPreview, PluginServer, PluginView, TriedServer } from "../api";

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
      servers: [{ name: "changelog", hash: "a" }],
    },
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
      unsupported: ["1 agent (agents/)", "hooks"],
      problems: [],
    },
    error: null,
    servers: [
      {
        ...server({ name: "changelog", command: "node", runs: "node ~/Library/Application Support/dev.openharness.app/plugins/release-kit/files/server/index.js" }),
        on: true,
        changed: false,
        status: { state: "running", serverName: "changelog", protocolVersion: "2025-11-25", toolCount: 3 },
        stderr: [],
        tools: ["list_tags", "commits_since", "pull_requests_since"],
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
    },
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
      unsupported: [],
      problems: [],
    },
    error: null,
    servers: [
      {
        ...server({ name: "fetch", command: "uvx", args: ["mcp-server-fetch"], runs: "uvx mcp-server-fetch", downloads: true }),
        on: false,
        changed: true,
        status: { state: "stopped" },
        stderr: [],
        tools: [],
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
    unsupported: ["2 agents (agents/)", "hooks", "plugin settings (userConfig)"],
    problems: [],
  },
  url: "https://github.com/example/db-tools",
  source: { owner: "example", repo: "db-tools", gitRef: null, subpath: "" },
  gitRef: "main",
  sha: "9b2e71d04c55",
  skipped: ["assets/demo.gif (binary)"],
  updateOf: null,
  serversOn: ["sqlite"],
  conflict: null,
};

export const PLUGIN_TRIED: Record<string, TriedServer> = {
  sqlite: { tools: [{ name: "query", description: "" }, { name: "tables", description: "" }, { name: "explain", description: "" }], error: null, stderr: [] },
};
