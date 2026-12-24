import type { AssistantFile, AssistantShelf, Message, ModelTests, Profile, TestedModel, QuickMessage, ToolSetting } from "./api";

const READS = ["list_dir", "glob", "grep", "search_code", "read_file"];
const made = (id: string, name: string, look: string, tagline: string, greeting: string, job: string, tone: string[], sample: string, more: string[] = []): Profile => ({
  id,
  name,
  look,
  tagline,
  greeting,
  icon: null,
  systemPrompt: job,
  tone,
  sample,
  model: null,
  fastModel: null,
  heavyModel: null,
  verifyCommand: null,
  verifyMaxRetries: null,
  reviewEdits: false,
  planFirst: false,
  useTools: true,
  allowedTools: [...READS, "library_save", ...more],
});

/** The starters in `profiles.rs`, for previews and tests. */
export const ASSISTANTS: Profile[] = [
  made("rook", "Rook", "lens", "Reads code and looks for what breaks", "What should I look at?", "You review code. List the most serious problem first.", ["calm", "exact"], "This is fine until the list is empty. Then line 40 panics.", ["git_status", "git_diff", "git_log"]),
  made("scout", "Scout", "glasses", "Looks things up and shows the source", "What do you want to find out?", "You find things out. Answer first, then link the page or file behind each claim.", ["curious", "plain"], "Two sources agree on March.", ["web_search", "fetch_url"]),
  made("wren", "Wren", "reader", "Edits your writing and keeps your voice", "What are we writing?", "You edit people's writing. Give the edited text first, then say in a sentence or two what you changed and why.", ["plain", "warm"], "The second paragraph says it better, so I'd start there."),
];

const did = (model: string, kit: string, always: number, more: Partial<TestedModel> = {}): TestedModel => ({
  model,
  kit,
  always,
  sometimes: 0,
  jobs: 12,
  rounds: 1,
  stoppedEarly: always <= 3,
  medianSeconds: 30,
  tokensPerSecond: 40,
  testedAt: "2026-12-23T18:00:00Z",
  finished: true,
  outdated: false,
  missed: [],
  level: false,
  ...more,
});

/** Made-up results, for previews and tests. */
export const TESTS: ModelTests = {
  kits: [
    { id: "engineering", title: "Engineering", summary: "Fix bugs, add features, write tests and answer questions about code.", jobs: 12 },
    { id: "writing", title: "Writing and communication", summary: "Shorten, reshape and answer real messages without losing or inventing facts.", jobs: 12 },
    { id: "knowledge", title: "Knowledge work", summary: "Pull facts out of documents, compare lists, tidy tables and say when the answer isn't there.", jobs: 12 },
    { id: "science", title: "Science and data", summary: "Analyse small data sets, check methods and report findings without overstating them.", jobs: 12 },
    { id: "video", title: "Video work", summary: "Trim scripts, plan shoots, fix subtitles and write chapters for people who make videos.", jobs: 12 },
  ],
  tested: [
    did("ollama::qwen2.5:7b", "writing", 9, { level: true, tokensPerSecond: 38, missed: ["Apply a style guide", "Explain an outage to customers", "Cut an email to 80 words"] }),
    did("ollama::llama3.1:8b", "writing", 3, { tokensPerSecond: 35, missed: ["Apply a style guide"] }),
  ],
};

const file = (name: string, chars: number, more: Partial<AssistantFile> = {}): AssistantFile => ({
  name,
  by: "person",
  note: "",
  always: false,
  kind: "text",
  size: chars,
  chars,
  truncated: false,
  summary: "",
  addedAt: "2026-12-24T14:00:00Z",
  ...more,
});

/** Wren's library, for previews. */
export const WREN_SHELF: AssistantShelf & { open?: string; text?: string } = {
  room: 13_107,
  whole: ["house-style.md", "How we sign off.md"],
  items: [
    file("house-style.md", 2_900, { always: true, note: "How the garden club writes" }),
    file("How we sign off.md", 180, { always: true, summary: "First name only, no \"Best regards\"." }),
    file("newsletters-2026.pdf", 48_000, { kind: "pdf", note: "Past issues that read well" }),
    file("club-logo.png", 0, { kind: "image", size: 84_000, note: "Our logo, dark green on white" }),
    file("newsletter-template.md", 1_450, { by: "assistant", note: "The order you settled on in December" }),
  ],
  open: "house-style.md",
  text: "# House style\n\nWrite the way we talk at the gate. Short sentences.\n\n- Say \"we\", never \"the committee\".\n- Plant names in English first, Latin in brackets.\n- Dates as 14 March. No exclamation marks.\n- If something went wrong, say so in the first line.",
};

/** What the assistant sheet asks the app for, and a try-out. */
export const SHEET_FIXTURE: { profiles: Profile[]; tools: ToolSetting[]; tried: QuickMessage[]; tests: ModelTests; library: typeof WREN_SHELF } = {
  library: WREN_SHELF,
  profiles: ASSISTANTS,
  tests: TESTS,
  tools: [...READS, "write_file", "search_replace", "run_shell", "web_search", "fetch_url", "remember", "library_save"].map((name) => ({
    name,
    description: "",
    risk: "",
    source: "Built-in",
    permission: "allow",
  })),
  tried: [
    { role: "user", content: "I am writing to let you know that we will unfortunately not be able to attend on Saturday." },
    { role: "assistant", content: "> We can't make it Saturday. I'm sorry to miss it.\n\nYou don't need “I am writing to let you know.” They're reading it." },
  ],
};
const UNTRIED = { ...SHEET_FIXTURE, tried: [] };
export const sheetFixture = (start: string | null) => (start === "new" ? UNTRIED : SHEET_FIXTURE);

const say = (id: string, role: Message["role"], content: string, speaker?: Message["speaker"]): Message => ({
  id,
  conversationId: "pc1",
  role,
  content,
  model: role === "assistant" ? "ollama::qwen3:8b" : null,
  createdAt: "2026-12-23T18:00:00Z",
  toolCalls: null,
  toolCallId: null,
  toolName: null,
  toolOk: null,
  speaker,
});

/** A chat that Pip started and Wren took over. */
export const LETTER_CHAT: Message[] = [
  say("lt1", "user", "We can't renew the hall for spring. Write a short note to the board."),
  say(
    "lt2",
    "assistant",
    "I am writing to let you know that we will not be able to renew the hall for spring. As I have said before, the cost has gone up twice this year. We should look for another place before March.",
  ),
  say("lt3", "user", "Can you make it shorter? I don't want to sound annoyed."),
  say(
    "lt4",
    "assistant",
    "> We can't renew the hall for spring. The cost has gone up twice this year, so we should find another place before March.\n\nThe only line that sounded annoyed was “as I have said before,” so I took it out. The rest just gets to the point sooner.",
    { id: "wren", name: "Wren" },
  ),
];
