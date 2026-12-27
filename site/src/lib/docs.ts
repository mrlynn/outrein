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
      { slug: "getting-started", title: "Getting started", description: "Install Outrein, get a model that fits this Mac, and send your first message." },
      { slug: "install", title: "Install", description: "Homebrew, the disk image, the first open, and the command line tool." },
      { slug: "first-run", title: "First run", description: "Two screens: one model that fits this Mac, or the models a server already has, then a chat." },
      { slug: "switching", title: "Coming from ChatGPT or Claude", description: "Import your history, and see how chats, projects, memory and voice map to Outrein." },
      { slug: "import", title: "Import from ChatGPT or Claude", description: "Drop an export, check the preview, and bring chats onto this Mac." },
      { slug: "model-servers", title: "Model servers", description: "The built-in engine, Ollama, LM Studio, MLX, oMLX and any other OpenAI-compatible server, and how Outrein talks to each." },
    ],
  },
  {
    title: "Working with agents",
    pages: [
      { slug: "chat-and-agents", title: "Chat and agent runs", description: "Chat, Auto, the Tools switch, the built-in tools, plan mode, review, goals, subagents and Quick Ask." },
      { slug: "mentions", title: "Mentions", description: "Type @ to attach a file, folder, symbol, skill, or another chat to your message." },
      { slug: "assistants", title: "Assistants", description: "A name, a job, a voice and limits. On Home, every chat, Quick Ask and the menu bar." },
      { slug: "listen", title: "Listen", description: "Transcribe a call on this Mac, tell speakers apart, and write the notes afterwards." },
      { slug: "recipes", title: "Recipes", description: "Guided local projects with starters, a builder, Shared recipes, and import from a file." },
      { slug: "activity", title: "Activity", description: "The home for running work: what is running, what needs you, and what finished." },
      { slug: "memory-and-context", title: "Memory and context", description: "What the model saw, the quiet context chip, Memory under Library, and Dreams." },
      { slug: "approvals-and-safety", title: "Approvals and safety", description: "Allow, Ask and Deny, approval cards, folders, the shell sandbox, command rules and hooks." },
      { slug: "computer-use", title: "Computer use", description: "Let the agent read and press other Mac apps, with pictures, a pointer model and hard limits." },
      { slug: "projects", title: "Projects, threads and the wiki", description: "A project's brief, threads on their own branches, the project chat, the wiki and the library." },
    ],
  },
  {
    title: "Models",
    pages: [
      { slug: "auto", title: "Auto", description: "Pip picks a model from the ones on this Mac, and says which one and why." },
      { slug: "model-lab", title: "Models and the Model Lab", description: "Models, Family, Fingerprint, Compare, Test, Runs, Lessons and the token lens." },
      { slug: "job-kits", title: "Job kits", description: "Twelve real jobs with automatic checks, and scores in Models." },
      { slug: "adaptive-harness", title: "The adaptive harness", description: "Guard, tuning, self-check, handoff to a bigger model, and learning suggestions." },
      { slug: "prove", title: "Before and after", description: "outrein prove and Lab › Before and after: whether the adaptive harness helped on this Mac." },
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
      { slug: "sleep", title: "Sleep and dreaming", description: "Nights that read your chats, file project facts into wikis and leave memory changes for Morning review." },
      { slug: "ratchet", title: "Ratchet self-improvement", description: "A charter you approve, a backlog, and small measured changes that wait for your review." },
    ],
  },
  {
    title: "Around the app",
    pages: [
      { slug: "menu-bar", title: "The menu bar and Pip", description: "Pip's moods, the menu bar menu, approvals from the menu, Running now, Activity and Quick Ask." },
      { slug: "settings-and-privacy", title: "Settings and privacy", description: "Every Settings tab, memory, what leaves your Mac and where your data lives." },
      { slug: "usage-sharing", title: "Usage sharing", description: "Off unless you turn it on: exactly what is sent, what never is, and how to delete it." },
      { slug: "cli", title: "The command line", description: "The outrein command: run, import, listen, prove, kits, recipe, route, probes, lab, sleep and more." },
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
