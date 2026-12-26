import { Box, Link, Typography } from "@mui/material";
import { Shot } from "./Shot";
import { FeatureClip } from "./FeatureClip";
import { Eyebrow } from "./Section";

interface Row {
  eyebrow: string;
  title: string;
  body: string;
  points: string[];
  shot: string;
  clip?: string;
  alt: string;
  href?: string;
  hrefLabel?: string;
}

const ROWS: Row[] = [
  {
    eyebrow: "First run",
    title: "Two screens, then a chat.",
    body: "Outrein looks at this Mac and offers one model that fits, with a plain reason. If a model server is already running, Use what you already have is the other first choice.",
    points: ["Download progress shows size, speed and time left", "Listen, the command line tool and dreaming wait under Set up later", "The first chat has a few starters, including private by default"],
    shot: "welcome-empty",
    clip: "first-run",
    alt: "First run: Let's get you chatting, this Mac's chip and memory, and Qwen3.5 9B recommended because it fits.",
    href: "/docs/first-run",
    hrefLabel: "First run",
  },
  {
    eyebrow: "Auto",
    title: "Pip picks a model from this Mac.",
    body: "Once you have two or more models that can chat, fit in memory, and run on this Mac, new chats start on Auto. Pip weighs the wait to load a model against how likely a good answer is, then says which one and why.",
    points: ["Quick, Balanced and Careful set how long it may wait", "Why this one? shows the models it compared", "A model you pick yourself always wins"],
    shot: "auto-menu",
    alt: "A garden-bed chat on Auto, with the model menu open on Auto, Balanced, and the models on this Mac.",
    href: "/docs/auto",
    hrefLabel: "Auto",
  },
  {
    eyebrow: "Assistants",
    title: "A name, a job, a voice, and limits.",
    body: "Assistants stand on the box you type in on Home. Wren edits writing, Rook reviews code, Scout looks things up. Make your own from four questions. They come along in every chat, Quick Ask and the menu bar.",
    points: ["A new assistant can only read files until you switch more on", "The sheet lists models by how they did on jobs like the assistant's", "Quick Ask opens with whoever you asked last"],
    shot: "assistant-chat",
    clip: "assistants",
    alt: "A chat with Wren: a short letter to the board, Wren's edit, and Message Wren in the composer.",
    href: "/docs/assistants",
    hrefLabel: "Assistants",
  },
  {
    eyebrow: "Coming from elsewhere",
    title: "Bring chats from ChatGPT or Claude.",
    body: "Export your data there, then drop the zip here. Titles, times and the branch you last saw come across. Claude projects become Outrein projects. Everything stays on this Mac.",
    points: ["Import the same export again without making copies", "Dreaming leaves imported chats alone unless you ask", "A switching guide maps the names you already know"],
    shot: "import-preview",
    clip: "import",
    alt: "Import from ChatGPT or Claude: a ChatGPT export with 18 chats, All chats, and Import.",
    href: "/docs/switching",
    hrefLabel: "Coming from ChatGPT or Claude",
  },
  {
    eyebrow: "Listen",
    title: "Write a call down, on this Mac.",
    body: "Choose Listen to a call during a Zoom, Meet or other call. Lines appear as people speak, with your side and theirs kept apart. Speakers are numbered until you name them.",
    points: ["Ask about the call while it goes on", "Write the notes afterwards: what was decided, who does what, what is still open", "Needs macOS 14.4. The sound isn't kept"],
    shot: "listen-live",
    clip: "listen",
    alt: "Listen: Pip is listening to a Zoom call, with a transcript of Speaker 1, Speaker 2 and You.",
    href: "/docs/listen",
    hrefLabel: "Listen",
  },
  {
    eyebrow: "What the model saw",
    title: "A quiet chip, then the whole prompt.",
    body: "Each answer can show how full the window was. Open it to read every part of the prompt, with token counts, including what was left out and why. Memory under Library in the sidebar lists every saved fact, so you can search, edit, pin, forget, and scope it. Dreams, the Dream Journal, is a tab on Memory.",
    points: ["The inspector sits beside the answer", "Forget a memory, or leave one out of this chat next time", "A project memory stays in that project's chats"],
    shot: "context-inspector",
    alt: "What the model saw beside a short answer: system instructions, memories, a file, and one memory left out to fit.",
    href: "/docs/memory-and-context",
    hrefLabel: "Memory and context",
  },
  {
    eyebrow: "Dreaming",
    title: "It sleeps on your day.",
    body: "Put Outrein to sleep and it reads recent chats, files what it learned, and proposes memory changes. In the morning Memory › Dreams shows what it did, and nothing changes until you keep it.",
    points: ["Runs on your own models, overnight", "Keep, edit or reject each memory change", "Imported chats stay out unless you turn that on"],
    shot: "journal",
    clip: "dreaming",
    alt: "Memory with the Dreams tab selected: a night plate, Good morning, and a morning review of memory changes.",
    href: "/docs/sleep",
    hrefLabel: "Sleep and dreaming",
  },
  {
    eyebrow: "Gets smarter",
    title: "The harness adapts to the model on this Mac.",
    body: "A stuck turn stops calmly. Settings are tuned from how the model did here. Some models look over an answer once. When a small model falls short, the chat can offer a bigger one you already have. Suggestions wait for you.",
    points: ["Guard, tuning, self-check, handoff and learning suggestions", "A setting you chose stays yours", "Nothing switches models without a yes"],
    shot: "self-check",
    clip: "harness",
    alt: "A chat after self-check: the answer, and a note that it checked the answer against the request and fixed a mistake.",
    href: "/docs/adaptive-harness",
    hrefLabel: "The adaptive harness",
  },
  {
    eyebrow: "Proof",
    title: "See whether the harness helped, here.",
    body: "outrein prove and Lab › Before and after run the same tasks twice: once with the adaptive harness off, once with today's defaults. The report leads with a plain sentence, and a gap inside the noise is no clear difference.",
    points: ["The same tasks, the same seed for each pair", "Save the verdict as a card", "Job kits score a model on real jobs in the Model hub"],
    shot: "prove-score",
    clip: "proof",
    alt: "Before and after: Baseline and Adaptive bars for tool calling and coding, with a plain verdict for each.",
    href: "/docs/prove",
    hrefLabel: "Before and after",
  },
  {
    eyebrow: "Recipes",
    title: "Guided projects, with starters.",
    body: "A recipe walks a chat through stages, with its own tools and privacy. Five starters ship with the app. New recipe opens a builder. Shared lists recipes from GitHub when you open that tab. Import shows a preview before anything is added.",
    points: ["A card opens an overview, not a chat", "Export writes one .outrein-recipe file", "Recipes never carry code"],
    shot: "recipes",
    clip: "recipes",
    alt: "The Recipes gallery: Poetry Assistant, Meeting notes, Learn a topic, Careful code review and Letter drafter.",
    href: "/docs/recipes",
    hrefLabel: "Recipes",
  },
  {
    eyebrow: "Runs",
    title: "A run you can read like a landscape.",
    body: "Runs draws the selected run above its steps. Width is time, and the ground rises as the model's context window fills. Pip walks to the current step. A click opens that step.",
    points: ["Each model step keeps the exact request", "Fork from a step you edit, on a copy of the folder", "Failures collect repairs across runs"],
    shot: "runs-read",
    clip: "runs",
    alt: "Runs: a landscape of one chat, with Pip on the current step, and the reply of the selected model turn.",
    href: "/docs/model-lab#runs",
    hrefLabel: "Runs",
  },
  {
    eyebrow: "Running now",
    title: "See everything that's working, in one place.",
    body: "The line at the bottom of the sidebar says what Outrein is doing. Click it, or press Shift-Command-A, for chats, goals, Sleep, job kits, downloads and calls. Stop one there, or click it to go to it. See all in Activity opens the full home for running work.",
    points: ["Commands started in Terminal are listed too", "The list shows which models are in memory", "See all in Activity opens Activity"],
    shot: "running",
    clip: "running",
    alt: "Running now: a chat waiting for a test, Ratchet on a project, a job kit, a download, and a model in memory.",
    href: "/docs/menu-bar#running-now",
    hrefLabel: "Running now",
  },
  {
    eyebrow: "Activity",
    title: "The home for running work.",
    body: "Activity under Library in the sidebar lists what is running, what needs you, and what finished, grouped by day. Running now links here. Stop a run, answer an approval, open the result, or retry a failed chat or download.",
    points: ["History survives a restart", "A run cut off by a quit says Stopped when Outrein quit", "Quitting asks first if work is still going"],
    shot: "activity",
    alt: "Activity: a recipe writing actions, a download, Sleep, two items that need you, and finished work from yesterday.",
    href: "/docs/activity",
    hrefLabel: "Activity",
  },
];

export function FeatureRows() {
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: { xs: 9, md: 14 } }}>
      {ROWS.map((r, i) => (
        <Box
          key={r.shot}
          component="article"
          sx={{
            display: "grid",
            gridTemplateColumns: { xs: "1fr", md: i % 2 ? "minmax(0, 1.55fr) minmax(0, 1fr)" : "minmax(0, 1fr) minmax(0, 1.55fr)" },
            gap: { xs: 3.5, md: 7 },
            alignItems: "center",
          }}
        >
          <Box sx={{ order: { md: i % 2 ? 2 : 1 } }}>
            <Eyebrow>{r.eyebrow}</Eyebrow>
            <Typography variant="h3" sx={{ fontSize: "clamp(26px, 3vw, 34px)", lineHeight: 1.15, mt: 1, textWrap: "balance" }}>
              {r.title}
            </Typography>
            <Typography sx={{ mt: 2, color: "var(--oh-label-2)", fontSize: 17, textWrap: "pretty" }}>{r.body}</Typography>
            <Box component="ul" sx={{ m: 0, mt: 2.5, p: 0, listStyle: "none", display: "flex", flexDirection: "column", gap: 1 }}>
              {r.points.map((p) => (
                <Box component="li" key={p} sx={{ display: "flex", gap: 1.25, fontSize: 15, color: "var(--oh-label)" }}>
                  <Box component="span" aria-hidden sx={{ mt: "9px", width: 6, height: 6, borderRadius: "50%", bgcolor: "var(--oh-accent)", flexShrink: 0 }} />
                  {p}
                </Box>
              ))}
            </Box>
            {r.href && (
              <Typography sx={{ mt: 2.5, fontSize: 15 }}>
                <Link href={r.href} underline="hover" sx={{ color: "var(--oh-accent)" }}>
                  {r.hrefLabel}
                </Link>
              </Typography>
            )}
          </Box>
          <Box sx={{ order: { md: i % 2 ? 1 : 2 } }}>{r.clip ? <FeatureClip name={r.clip} alt={r.alt} /> : <Shot name={r.shot} alt={r.alt} />}</Box>
        </Box>
      ))}
    </Box>
  );
}

const MORE: [string, string][] = [
  ["Agent, with approvals", "Turn on Tools and the model works in a loop. Writes, shell and the web ask first. Return allows once, Esc denies."],
  ["MCP servers and plugins", "Add stdio or remote MCP servers, or paste the JSON you use in Claude Desktop, Cursor or VS Code."],
  ["Skills and slash commands", "Drop in a SKILL.md folder, or install a pack from GitHub. /name loads one for a message."],
  ["Projects", "A brief every chat reads first, a wiki the model maintains, and threads on their own branch."],
  ["Model Lab", "Turn on Show Lab and learning to compare two to four models and A/B a harness change with the noise shown."],
  ["Computer use", "With your say-so, the agent can read and press other Mac apps. Esc anywhere stops it."],
  ["Job kits", "Twelve real jobs for engineering, writing, knowledge work, science or video, with automatic checks."],
  ["Design system", "One shared look: spacing, type, radii, colour and motion, in light and dark."],
  ["Memory you can edit", "Memory under Library in the sidebar lists every saved fact. Search, pin, forget, and scope each one to Everywhere or one project. Dreams holds the Dream Journal."],
  ["Shared recipes", "Recipes › Shared fetches a list from GitHub only when you open that tab, then adds a recipe through the same import preview."],
  ["Homebrew or the disk image", "brew install --cask mrlynn/outrein/outrein, or drag Outrein from the DMG. Then Install Command Line Tool if you want outrein in Terminal."],
  ["Headless too", "The same harness from the terminal: outrein run, import, prove, kits, listen, recipe and route."],
];

export function MoreGrid() {
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr", lg: "repeat(2, 1fr)" }, gap: 2 }}>
      {MORE.map(([t, b]) => (
        <Box key={t} sx={{ p: 2.75, borderRadius: "14px", bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)" }}>
          <Typography component="h3" sx={{ fontWeight: 600, fontSize: 17 }}>
            {t}
          </Typography>
          <Typography sx={{ mt: 1, fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5 }}>{b}</Typography>
        </Box>
      ))}
    </Box>
  );
}
