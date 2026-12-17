import { Box, Typography } from "@mui/material";
import { Shot } from "./Shot";
import { Eyebrow } from "./Section";

interface Row {
  eyebrow: string;
  title: string;
  body: string;
  points: string[];
  shot: string;
  alt: string;
  only?: "light" | "dark";
}

const ROWS: Row[] = [
  {
    eyebrow: "Agent",
    title: "It does the work, and shows you every step.",
    body: "Turn on Tools and the model works in a loop until it has an answer: it lists, reads, searches and edits files in the chat's folder, runs shell commands, and fetches pages. Each step is a line you can open.",
    points: ["Shell runs in a macOS sandbox that can only write inside the workspace", "Changeset review: stage edits, then apply or reject a file or a hunk", "Revert a turn, or move the chat into its own Git worktree"],
    shot: "agent-run",
    alt: "Outrein's agent fixing a Breakout game: it lists the project, reads files and edits lib/game.js, with Pip working beside the step count.",
  },
  {
    eyebrow: "Permissions",
    title: "It asks before it does anything you haven't allowed.",
    body: "Every tool is Allow, Ask or Deny. Reads are allowed; writes, shell and the web ask first. Return allows once, Esc denies, and Always allow remembers.",
    points: ["Shell rules like allow npm test * or deny rm -rf*", "Hooks can rewrite, deny or ask about any call", "Profiles limit a chat to the tools you list"],
    shot: "folder-ask",
    alt: "An approval card: the model wants to write in ~/code/breakout, with Deny, Allow once, Always allow and Allow for this chat.",
  },
  {
    eyebrow: "Computer use",
    title: "It can use the apps on your Mac.",
    body: "With your say-so, the agent reads an app's windows, presses, types and scrolls there, and looks at the screen when it needs to. It never reads password fields, and Esc anywhere stops it.",
    points: ["Only the apps you list in Settings, approved per chat", "An overlay shows the app in use; touch it yourself and the agent pauses", "Screenshots for models that see, the window outline for those that don't"],
    shot: "computer-ask",
    alt: "The model asks to use Calculator, explaining it can read Calculator's windows (never password fields) and press, type and scroll there.",
  },
  {
    eyebrow: "Projects",
    title: "Projects that remember what they're for.",
    body: "A project keeps a brief every chat reads first, a wiki the model maintains, a library of files, and threads that run on their own branch while you do something else.",
    points: ["First steps suggested from the brief", "Threads report back when they're ready for review", "A per-project wiki the model reads before it works"],
    shot: "projects",
    alt: "The Garden project page: a brief, suggested first steps with Start and Queue, running threads and a six-page wiki.",
  },
  {
    eyebrow: "Model Lab",
    title: "Know how a model behaves on this Mac.",
    body: "Fingerprint a model with probes for tool calling, JSON, reasoning, code, long-context recall and speed. Overlay two to four models, stream one prompt to all of them, and A/B a harness change with the noise shown.",
    points: ["A leaderboard of your own runs, with tokens per second and memory", "Token lens shows where a model hesitated", "Experiment cards you can export and re-run elsewhere"],
    shot: "compare",
    alt: "Compare: a radar fingerprint overlaying qwen2.5:7b, llama3.1:8b and mistral:7b across instruction following, JSON, tool calling, reasoning, code, long context, refusal, verbosity and speed.",
  },
  {
    eyebrow: "Runs",
    title: "A debugger for every run.",
    body: "Each model step keeps the exact request: messages, tool schemas and options. Step through a run on a timeline, see what filled the context window, and fork from any step with an edit to see what changes.",
    points: ["Failures collect every tool-JSON repair across runs", "Watt-hours and cost estimates, labelled as estimates", "Forks run on a copy of the workspace"],
    shot: "runs",
    alt: "The Runs debugger: lanes for setup, model turns, tool calls and repairs, and the full request of model turn 1.",
  },
  {
    eyebrow: "Sleep & Dream",
    title: "It sleeps on your day.",
    body: "Put Outrein to sleep and it reads the day's chats, files what it learned in project wikis, and proposes memory changes. In the morning the Dream Journal shows what it did, and nothing changes until you keep it.",
    points: ["Runs on your own models, overnight", "Keep, edit or reject each memory change", "Wake it any time; what it learned so far is kept"],
    shot: "journal",
    alt: "The Dream Journal: a night plate, 'Good morning', and a morning review of memory changes to keep, edit or reject.",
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
          </Box>
          <Box sx={{ order: { md: i % 2 ? 1 : 2 } }}>
            <Shot name={r.shot} alt={r.alt} only={r.only} />
          </Box>
        </Box>
      ))}
    </Box>
  );
}

const MORE: [string, string][] = [
  ["MCP servers and plugins", "Add stdio or remote MCP servers, or paste the JSON you use in Claude Desktop, Cursor or VS Code. Plugins bundle connectors, skills and hooks."],
  ["Skills and slash commands", "Drop in a SKILL.md folder, or install a pack from GitHub. The model loads a skill when a task matches; /name loads one for a message."],
  ["Subagents", "Hand a self-contained task to a subagent with a clean context and its own model. Only its report comes back."],
  ["Any model can call tools", "Native tool calling where the model has it, a prompt-based fallback where it doesn't, and Auto to find out."],
  ["Images, made on your Mac", "A built-in image engine on MLX, or your own ComfyUI, Draw Things or OpenAI-compatible server. A vision model can check the result and redo it."],
  ["Files pane", "Everything the chat made, attached or touched, in a pane beside it: Markdown, code, images and diffs."],
  ["Git, the careful way", "Work in a new worktree on its own branch, and commit only the files you applied, with your hooks and config."],
  ["Headless too", "The same harness from the terminal: outrein run, transcripts as Markdown, and switches for every tool."],
];

export function MoreGrid() {
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr", lg: "repeat(4, 1fr)" }, gap: 2 }}>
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
