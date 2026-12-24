/**
 * The docs' table of contents. Each page is an MDX file in src/content/docs named
 * by its slug. The sidebar, the page header, previous/next links and search all
 * read this list, so adding a page means adding the file and one line here.
 */
export interface DocPage {
  slug: string;
  title: string;
  /** One sentence for the page header, cards and search. */
  description: string;
}

export interface DocGroup {
  title: string;
  pages: DocPage[];
}

export const DOC_GROUPS: DocGroup[] = [
  {
    title: "Start here",
    pages: [
      { slug: "getting-started", title: "Getting started", description: "Install Outrein, get a model for the built-in engine or connect a server, and send your first message." },
      { slug: "switching", title: "Coming from ChatGPT or Claude", description: "Import your history, and see how chats, projects, memory and voice map to Outrein." },
      { slug: "model-servers", title: "Model servers", description: "The built-in engine, Ollama, LM Studio, MLX, oMLX and any other OpenAI-compatible server, and how Outrein talks to each." },
    ],
  },
  {
    title: "Working with agents",
    pages: [
      { slug: "chat-and-agents", title: "Chat and agent runs", description: "Chat, the Tools switch, the built-in tools, plan mode, review, goals, subagents and Quick Ask." },
      { slug: "approvals-and-safety", title: "Approvals and safety", description: "Allow, Ask and Deny, approval cards, folders, the shell sandbox, command rules and hooks." },
      { slug: "computer-use", title: "Computer use", description: "Let the agent read and press other Mac apps, with pictures, a pointer model and hard limits." },
      { slug: "projects", title: "Projects, threads and the wiki", description: "A project's brief, threads on their own branches, the project chat, the wiki and the library." },
    ],
  },
  {
    title: "Models",
    pages: [
      { slug: "model-lab", title: "Models and the Model Lab", description: "The model hub, Family, Fingerprint, Compare, Test, Runs, Lessons and the token lens." },
      { slug: "discovery", title: "New model discovery", description: "The release feed, the Home ticker, what gets featured, and a quick check against your current model." },
    ],
  },
  {
    title: "Extending Outrein",
    pages: [
      { slug: "skills-and-plugins", title: "Skills and plugins", description: "SKILL.md skills, slash commands, skill packs from GitHub, plugins, marketplaces and panels." },
      { slug: "mcp", title: "MCP servers", description: "Connect local and remote Model Context Protocol servers and use their tools with approvals." },
    ],
  },
  {
    title: "While you're away",
    pages: [
      { slug: "sleep", title: "Sleep and the Dream Journal", description: "Nights that read your chats, file project facts into wikis and leave memory changes for Morning review." },
      { slug: "ratchet", title: "Ratchet self-improvement", description: "A charter you approve, a backlog, and small measured changes that wait for your review." },
    ],
  },
  {
    title: "Around the app",
    pages: [
      { slug: "menu-bar", title: "The menu bar and Pip", description: "Pip's moods, the menu bar menu, approvals from the menu and Quick Ask." },
      { slug: "settings-and-privacy", title: "Settings and privacy", description: "Every Settings tab, memory, what leaves your Mac and where your data lives." },
      { slug: "cli", title: "The command line", description: "The outrein command: run, goal, probes, lab, cards, sleep, ratchet, skills, plugins and wiki." },
    ],
  },
];

export const DOC_PAGES: DocPage[] = DOC_GROUPS.flatMap((g) => g.pages);

export const GLOSSARY_PAGE: DocPage = {
  slug: "glossary",
  title: "Glossary",
  description: "Outrein's own words, and the local-model terms you meet along the way.",
};

export function docBySlug(slug: string): DocPage | undefined {
  return DOC_PAGES.find((p) => p.slug === slug);
}

export function docHref(slug: string): string {
  return `/docs/${slug}`;
}

/** The pages before and after this one, in sidebar order. */
export function neighbours(slug: string): { prev?: DocPage; next?: DocPage } {
  const all = [...DOC_PAGES, GLOSSARY_PAGE];
  const i = all.findIndex((p) => p.slug === slug);
  return { prev: i > 0 ? all[i - 1] : undefined, next: i >= 0 && i < all.length - 1 ? all[i + 1] : undefined };
}
