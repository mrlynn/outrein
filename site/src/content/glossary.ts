/**
 * The glossary. Definitions may hold [links](/docs/…) and `code`; both render on
 * the glossary page and are stripped for search. `id` is the anchor, so keep it
 * stable: other pages link to /docs/glossary#<id>.
 */
export type TermKind = "outrein" | "local";

export interface Term {
  id: string;
  term: string;
  kind: TermKind;
  aka?: string[];
  definition: string;
}

export const GLOSSARY: Term[] = [
  // ---------- Outrein ----------
  {
    id: "agent-mode",
    term: "Agent mode",
    kind: "outrein",
    aka: ["Tools"],
    definition:
      "A chat with tools on, which is how a new chat starts. The model calls tools in a loop until it has an answer: it reads files, edits them and runs commands. With tools off, from the composer's Tools button, it only talks. See [Chat and agent runs](/docs/chat-and-agents#agent-mode).",
  },
  {
    id: "allow-ask-deny",
    term: "Allow, Ask, Deny",
    kind: "outrein",
    aka: ["Permissions"],
    definition:
      "The three settings every tool has. Allow runs it, Ask shows an [approval card](#approval-card) first, Deny refuses it. Reads start at Allow. Writes, the shell and the web start at Ask. See [Approvals and safety](/docs/approvals-and-safety).",
  },
  {
    id: "approval-card",
    term: "Approval card",
    kind: "outrein",
    definition:
      "The card a chat shows when a tool set to Ask wants to run. Return allows it once, Esc denies it, and Always allow flips the tool to Allow. Folders, apps and branches get cards of their own. You can also answer from the [menu bar](/docs/menu-bar).",
  },
  {
    id: "backend-key",
    term: "Backend key",
    kind: "outrein",
    aka: ["backend::model"],
    definition:
      "How Outrein names a model: the server's id, two colons, then the model, such as `engine::Qwen3-8B-Q4_K_M`, `ollama::qwen3:8b` or `lmstudio::…`. The command line takes these with `-m`. `outrein list models` prints them.",
  },
  {
    id: "backup",
    term: "Backup",
    kind: "outrein",
    definition:
      "A ZIP archive (`.outreinbackup`) holding your chats, projects, memory, assistants, settings and more, with a manifest and SHA-256 checksums. Save or restore it under Settings, then General, then Your data. Saved API keys are excluded; restore takes effect on the next launch.",
  },
  {
    id: "bake-off",
    term: "Bake-off",
    kind: "outrein",
    definition:
      "One task, pinned with a prompt and a workspace, run on two or more models. Each gets its own copy of the folder, and the scores and diffs are saved. Applying a winner opens its patch in [changeset review](#changeset-review). In Test › Bake-off.",
  },
  {
    id: "brief",
    term: "Brief",
    kind: "outrein",
    definition:
      "A project's short page of status, key facts and decisions, kept at `pages/brief.md` in its [wiki](#wiki). Every chat in the project reads it first. Chats and [Sleep](#sleep) keep it current. See [Projects](/docs/projects#the-brief).",
  },
  {
    id: "built-in-engine",
    term: "Built-in engine",
    kind: "outrein",
    aka: ["engine::"],
    definition:
      "The [llama.cpp](#llama-cpp) server that ships inside Outrein, so [GGUF](#gguf) models run with nothing else installed: Metal on Apple silicon, CPU on Intel. Its models are named `engine::<file>`. See [Built-in engine](/docs/model-servers#built-in-engine).",
  },
  {
    id: "card",
    term: "Card",
    kind: "outrein",
    aka: ["Experiment card"],
    definition:
      "A saved probe scorecard, bake-off or Lab result with everything needed to run it again: model digest, quantization, harness variant, chip, memory and OS. Export it as JSON or PNG, or re-run someone else's. A re-run says similar or different, never identical.",
  },
  {
    id: "changeset-review",
    term: "Changeset review",
    kind: "outrein",
    aka: ["Review"],
    definition:
      "An optional mode where `write_file` and `search_replace` stage their edits. At the end of the turn you get one review with each diff and can apply or reject the whole changeset, a file or a hunk. Off by default.",
  },
  {
    id: "charter",
    term: "Charter",
    kind: "outrein",
    definition:
      "What [Ratchet](#ratchet) works toward and the rules it works under: a mission, metrics, gates that must never get worse, off-limits paths, lanes, a budget and review limits. You hone it with five questions and approve it. Nothing runs without one. See [Ratchet](/docs/ratchet#the-charter).",
  },
  {
    id: "check-command",
    term: "Check command",
    kind: "outrein",
    definition:
      "A command that proves work is done, such as `npm test`. A [goal](#goal) is met only when its check exits 0, never on the model's say-so. Ratchet's fix and tool items need one too.",
  },
  {
    id: "command-rules",
    term: "Command rules",
    kind: "outrein",
    definition:
      "Patterns for shell commands, such as allow `npm test *` or deny `rm -rf*`, checked before the `run_shell` permission. A deny on any part of a line wins. In Settings › Agent & Tools.",
  },
  {
    id: "computer-use",
    term: "Computer use",
    kind: "outrein",
    definition:
      "Letting the agent read and press other Mac apps through the accessibility tree, and optionally see one app's window. Off by default, and never for Outrein, System Settings, terminals or password managers. See [Computer use](/docs/computer-use).",
  },
  {
    id: "context-meter",
    term: "Context meter",
    kind: "outrein",
    definition:
      "A bar showing what filled a model's [context window](#context-window): system prompt, tools, history and reply. It flags a prompt the server truncated. On the Runs debugger and, for the prompt layers, on a project's page.",
  },
  {
    id: "cycle",
    term: "Cycle",
    kind: "outrein",
    definition:
      "One try at one [backlog](/docs/ratchet#the-backlog) item: propose a small change, measure it against the current build with [fitness](#fitness), then keep or reject it. A kept change waits for you to apply or discard.",
  },
  {
    id: "dream-journal",
    term: "Dream Journal",
    kind: "outrein",
    definition:
      "Where each [night](#night) is recorded: what Outrein read, what it learned, what it filed into wikis, and the memory changes waiting for [Morning review](#morning-review). It lives on the Dreams tab of Memory under Library, and still holds the Ratchet logbook. Models in any chat can read it with the `dream_journal` tool. See [Sleep](/docs/sleep#the-dream-journal).",
  },
  {
    id: "family",
    term: "Family",
    kind: "outrein",
    aka: ["Lineage"],
    definition:
      "A graph of base models, fine-tunes, quantizations, merges and adapters, from Hugging Face cards and Ollama's model info. A solid edge was named by the source. A dashed edge is inferred. In Models › Family.",
  },
  {
    id: "first-run",
    term: "First run",
    kind: "outrein",
    definition:
      "The two screens the first time Outrein opens: one model that fits this Mac, or the models a server already has, then a chat. Listen, the command line tool and dreaming wait under Set up later. See [First run](/docs/first-run).",
  },
  {
    id: "fingerprint",
    term: "Fingerprint",
    kind: "outrein",
    definition:
      "A radar of how a model behaved on your Mac across nine axes: instruction following, JSON, tool calling, reasoning, code, long-context recall, refusal, verbosity and speed. Built only from your own probe runs. An axis with no samples stays empty.",
  },
  {
    id: "fitness",
    term: "Fitness",
    kind: "outrein",
    definition:
      "How Ratchet judges a change: the bench runs on the current build and the candidate, tier by tier, and the candidate is kept only if it is better beyond noise, nothing regressed and held-out tasks are no worse.",
  },
  {
    id: "folder-card",
    term: "Folder card",
    kind: "outrein",
    definition:
      "The card that asks for a folder outside the chat's own when a tool needs one: Allow for this chat, Always allow, Allow once or Deny. Some folders, such as `~/.ssh` and `~/Library`, can never be allowed. See [Folders](/docs/approvals-and-safety#folders-outside-the-chat).",
  },
  {
    id: "fork",
    term: "Fork",
    kind: "outrein",
    definition:
      "Re-running a saved model step with one thing changed (the system prompt, a message, a tool result or a sampling setting) on a temporary copy of the workspace, to see what would have happened. From the Runs debugger.",
  },
  {
    id: "guard",
    term: "Guard",
    kind: "outrein",
    aka: ["Loop guard", "Stall guard"],
    definition:
      "What stops a stuck turn: the same call repeating, going in circles, one tool that keeps failing, calls that can't be run, or replies that keep hitting the length limit. The model is warned first. See [The adaptive harness](/docs/adaptive-harness#guard).",
  },
  {
    id: "handoff",
    term: "Handoff",
    kind: "outrein",
    definition:
      "When a turn gets stuck, or needs something the model measured as weak at, the chat can offer to continue with a bigger model you already have. Nothing switches without a yes. See [The adaptive harness](/docs/adaptive-harness#handoff).",
  },
  {
    id: "import",
    term: "Import",
    kind: "outrein",
    definition:
      "Bringing chats from a ChatGPT or Claude export onto this Mac. File › Import from ChatGPT or Claude…, or `outrein import`. Nothing is uploaded. See [Import](/docs/import).",
  },
  {
    id: "job-kit",
    term: "Job kit",
    kind: "outrein",
    aka: ["Kits"],
    definition:
      "A set of real jobs for one kind of work, with automatic checks. Engineering, writing, knowledge work, science and video. Scores show on a model's page in Models. See [Job kits](/docs/job-kits).",
  },
  {
    id: "learning-suggestions",
    term: "Learning suggestions",
    kind: "outrein",
    definition:
      "When the same failure keeps coming back, or Lab shows one setting beat another, the model's settings list suggests a change with its evidence. Nothing changes until you accept it. See [The adaptive harness](/docs/adaptive-harness#learning-suggestions).",
  },
  {
    id: "listen",
    term: "Listen",
    kind: "outrein",
    definition:
      "Writing down a call on this Mac. Lines appear as people speak, speakers are numbered until you name them, and Write the notes afterwards. Needs macOS 14.4. The sound isn't kept. See [Listen](/docs/listen).",
  },
  {
    id: "goal",
    term: "Goal",
    kind: "outrein",
    aka: ["Goal mode", "/goal"],
    definition:
      "One objective and a [check command](#check-command). The agent takes turn after turn in its own git worktree until the check passes, runs out of budget or gets stuck, then hands you a branch to merge or discard. See [Goals](/docs/chat-and-agents#goals).",
  },
  {
    id: "hooks",
    term: "Hooks",
    kind: "outrein",
    definition:
      "Shell commands you set to run at turn start, before and after each tool call, and at turn stop. A hook can deny, ask, rewrite a call's arguments or add context. In Settings › Advanced › Hooks.",
  },
  {
    id: "lab",
    term: "Lab",
    kind: "outrein",
    aka: ["Harness A/B"],
    definition:
      "An A/B test of the harness: one model, two variants that differ in one dial, repeated N times. The scorecard shows the mean, the spread and whether the gap is within the noise. In Test › Lab.",
  },
  {
    id: "lanes",
    term: "Lanes",
    kind: "outrein",
    definition:
      "The kinds of change [Ratchet](#ratchet) may try: `tune` (per-model settings, no code), `fix` (a small bug fix with a test), `tool` (better tool behaviour) and `bench` (proposes new bench tasks for you to add).",
  },
  {
    id: "library",
    term: "Library",
    kind: "outrein",
    definition:
      "A project's files in one list: files you added, files its chats made, and the wiki's sources. A pinned file goes into every prompt. An unpinned one is named and found with `library_search` when needed.",
  },
  {
    id: "living-plates",
    term: "Living plates",
    kind: "outrein",
    definition:
      "The engraved land on Home, Welcome, Sleep and the Dream Journal that drifts slowly, turns to the place the greeting is about and follows the time of day. Off in Settings › General, and always still with Reduce Motion or Low Power Mode.",
  },
  {
    id: "sidebar-library",
    term: "Library",
    kind: "outrein",
    aka: ["Sidebar Library"],
    definition:
      "The folded sidebar group under Search. Open it for Recipes, Models, Activity, Memory and Connect apps. When Lab is on, Model Lab sits inside it too. It stays folded until you open it, and opens by itself on one of those screens. Dreams, the Dream Journal, is a tab on Memory. ⌘K and the usual shortcuts still reach every item.",
  },
  {
    id: "model-lab",
    term: "Model Lab",
    kind: "outrein",
    definition:
      "The group inside Library with Compare, Test, Runs and Lessons. It shows when Settings › General › Show Lab and learning is on. Turning it off hides those screens and keeps what they saved. See [the Model Lab](/docs/model-lab).",
  },
  {
    id: "morning-review",
    term: "Morning review",
    kind: "outrein",
    definition:
      "Memory changes a night proposed, waiting on Memory › Dreams for you. Keep, edit or reject each one, or mark it wrong so later nights don't suggest it again. A night never changes memory by itself.",
  },
  {
    id: "night",
    term: "Night",
    kind: "outrein",
    definition:
      "One run of [Sleep](#sleep): settle, sort, consolidate and verify. Nights are incremental, so a chat with nothing new costs nothing.",
  },
  {
    id: "pack",
    term: "Pack",
    kind: "outrein",
    aka: ["Probe pack"],
    definition:
      "A set of probes with a manifest, from a folder or a Git URL. Packs are JSON and TOML only. Outrein never runs code from one. The built-in suite ships as a pack. In Test › Packs.",
  },
  {
    id: "activity",
    term: "Activity",
    kind: "outrein",
    definition:
      "The home for running work: what is running, what needs you, and what finished, grouped by day. Running now links here with See all in Activity. See [Activity](/docs/activity).",
  },
  {
    id: "auto-model",
    term: "Auto",
    kind: "outrein",
    aka: ["Auto model picker"],
    definition:
      "Pip picks a model from the ones on this Mac, then says which one and why. New chats start on Auto once two or more models can chat. A model you pick yourself always wins. See [Auto](/docs/auto).",
  },
  {
    id: "pip",
    term: "Pip",
    kind: "outrein",
    definition:
      "Outrein's bird. Illustrated Pip, from 40px up, has living eyes that blink, follow the pointer and take on the mood of the work: listening, thinking, streaming, done or gone wrong. From 64px the idle drawing is layered, so the head, wing, tail and body can move a little on their own. Assistant birds use the same living eyes in their own ink; only the assistant running the chat takes those moods. They rest with Reduce Motion or Low Power Mode. Pip greets you on Home, works beside a running reply, dreams on the Sleep screen and sits in the menu bar, where its pose says what Outrein is doing. See [The menu bar and Pip](/docs/menu-bar).",
  },
  {
    id: "plan-mode",
    term: "Plan mode",
    kind: "outrein",
    aka: ["Plan first"],
    definition:
      "A turn that starts with read-only tools and must end in a numbered plan. You approve it, edit it, ask for a revision or reject it. Only an approved plan unlocks the full tool set.",
  },
  {
    id: "plates",
    term: "Plates",
    kind: "outrein",
    definition:
      "Outrein's engraved illustrations, drawn as SVG in evergreen ink on sea-glass paper: the harbour, lighthouse, gate, windmill, bridge, fields and village of the home screen, and the empty-state vignettes. See also [living plates](#living-plates).",
  },
  {
    id: "plugin",
    term: "Plugin",
    kind: "outrein",
    definition:
      "One folder that brings skills, slash commands, MCP servers, helper agents and hooks together. Outrein reads the layouts Claude Code, VS Code, Cursor and others already use, and installs from GitHub, a folder or a marketplace. See [Skills and plugins](/docs/skills-and-plugins#plugins).",
  },
  {
    id: "pointer-model",
    term: "Pointer model",
    kind: "outrein",
    definition:
      "A small vision model that finds where to click in a picture of a window, for the `locate` tool. It works even when the chat's own model can't see. Picked in Settings › Agent & Tools › Computer use.",
  },
  {
    id: "probes",
    term: "Probes",
    kind: "outrein",
    definition:
      "Short tests of one behaviour each: tool calling, instruction following, reasoning, code with a Python check, needle in a haystack, structured output, refusal, verbosity and speed. They feed the [fingerprint](#fingerprint) and the leaderboard.",
  },
  {
    id: "adaptive-harness",
    term: "Adaptive harness",
    kind: "outrein",
    definition:
      "How Outrein uses what it measured about a model on this Mac: the [guard](#guard), [tuning](#tuning), [self-check](#self-check), [handoff](#handoff) and [learning suggestions](#learning-suggestions). See [The adaptive harness](/docs/adaptive-harness).",
  },
  {
    id: "assistant",
    term: "Assistant",
    kind: "outrein",
    aka: ["Profile", "Agent profile"],
    definition:
      "A saved setup for a chat: a name, a job, a voice, limits, a default model and an allow-list of tools. An assistant's tools are the only ones the model sees. Wren, Rook and Scout come with the app. See [Assistants](/docs/assistants).",
  },
  {
    id: "project",
    term: "Project",
    kind: "outrein",
    definition:
      "A name, a goal, a folder, instructions and files that every chat in it shares, plus a [brief](#brief), a [wiki](#wiki), [threads](#thread) and a library. See [Projects](/docs/projects).",
  },
  {
    id: "project-chat",
    term: "Project chat",
    kind: "outrein",
    aka: ["Coordinator"],
    definition:
      "A chat with the project as a whole. It reads the goal, the brief and one short card per thread, and can start, queue or stop threads within the [working style](#working-style) you set. Off until you turn it on.",
  },
  {
    id: "quick-ask",
    term: "Quick Ask",
    kind: "outrein",
    definition:
      "A global shortcut that opens a small floating window answering with one model and no tools. ⌘Return moves the exchange into a full chat. Set up in Settings › General.",
  },
  {
    id: "quick-check",
    term: "Quick check",
    kind: "outrein",
    definition:
      "From a new release's page: pull the model, then run eight quick probes on it and on your current model, with a verdict and a table per category. The results land in the leaderboard. See [New model discovery](/docs/discovery#quick-check).",
  },
  {
    id: "prove",
    term: "Prove",
    kind: "outrein",
    aka: ["Before and after"],
    definition:
      "A fair comparison of the adaptive harness: the same tasks twice, Baseline with the harness off and Adaptive with today's defaults. A gap inside the noise is no clear difference. `outrein prove`, or Lab › Before and after. See [Before and after](/docs/prove).",
  },
  {
    id: "recipe",
    term: "Recipe",
    kind: "outrein",
    definition:
      "A guided local project: JSON and Markdown stages, skills, tools and privacy. Five starters ship with the app. New recipe opens a builder. Shared lists recipes from GitHub. A recipe never carries code. See [Recipes](/docs/recipes).",
  },
  {
    id: "memory",
    term: "Memory",
    kind: "outrein",
    definition:
      "Facts Outrein keeps for later chats. Memory under Library in the sidebar lists every saved fact so you can search, edit, pin, forget, and scope it to Everywhere or one project. The Dreams tab holds the Dream Journal. Each answer can also show what the model saw. See [Memory and context](/docs/memory-and-context).",
  },
  {
    id: "running-now",
    term: "Running now",
    kind: "outrein",
    definition:
      "A compact live list of everything Outrein is working on: chats, goals, Ratchet, Sleep, job kits, probes, downloads and calls. Click the line at the bottom of the sidebar, or press ⇧⌘A. See all in Activity opens [Activity](/docs/activity), the home for running work. See [Running now](/docs/menu-bar#running-now).",
  },
  {
    id: "self-check",
    term: "Self-check",
    kind: "outrein",
    definition:
      "A model that tends to miss parts of a request looks over its answer once before finishing, and fixes clear mistakes. The first draft stays in Runs. See [The adaptive harness](/docs/adaptive-harness#self-check).",
  },
  {
    id: "tuning",
    term: "Tuning",
    kind: "outrein",
    definition:
      "Settings chosen from how a model did on this Mac: how it calls tools, how long its instructions are, when long chats are summarized, which tools it sees, and its temperature. A setting you chose stays yours. See [The adaptive harness](/docs/adaptive-harness#tuning).",
  },
  {
    id: "ratchet",
    term: "Ratchet",
    kind: "outrein",
    aka: ["Ratchet"],
    definition:
      "Outrein's self-improvement loop for a project: under an approved [charter](#charter) it tries one small change at a time, measures it, and keeps only what beats the current build. It never applies a change by itself. See [Ratchet](/docs/ratchet).",
  },
  {
    id: "recall-map",
    term: "Recall map",
    kind: "outrein",
    definition:
      "A grid that plants one fact at several depths in several prompt lengths and draws whether the model still finds it. It shows where long context starts to fail. In Test › Recall.",
  },
  {
    id: "repair",
    term: "Repair",
    kind: "outrein",
    definition:
      "What the harness does when a model's tool call doesn't parse or doesn't fit the schema: it tells the model what went wrong instead of running it. Runs shows the raw text, and Failures collects repairs across runs.",
  },
  {
    id: "runs",
    term: "Runs",
    kind: "outrein",
    definition:
      "Eval and experiment history in Model Lab: a debugger for every chat, comparison, probe, bake-off, fork or Lab trial. Each model step keeps the exact request. Step through on a timeline, read the [context meter](#context-meter) and [fork](#fork) from any step. Live work lives in Activity.",
  },
  {
    id: "sandbox",
    term: "Shell sandbox",
    kind: "outrein",
    aka: ["Seatbelt"],
    definition:
      "On macOS, `run_shell` runs inside Seatbelt by default: a command can read anywhere but write only in the chat's folder, allowed folders, temp folders and package caches.",
  },
  {
    id: "scratch-folder",
    term: "Scratch folder",
    kind: "outrein",
    definition:
      "The folder a chat works in when you haven't chosen one, under the app's data folder. You can open it, save a file elsewhere or move everything into a real folder.",
  },
  {
    id: "skill",
    term: "Skill",
    kind: "outrein",
    definition:
      "A folder with a `SKILL.md`: a name, a description and instructions for one kind of task. The model sees only names and descriptions and loads a skill with `load_skill` when a task matches. See [Skills](/docs/skills-and-plugins#skills).",
  },
  {
    id: "skill-pack",
    term: "Skill pack",
    kind: "outrein",
    definition:
      "A GitHub repository full of skills, such as gstack or Matt Pocock's skills. You see every skill before installing, nothing in a pack runs, and pack skills start as slash commands only.",
  },
  {
    id: "slash-command",
    term: "Slash command",
    kind: "outrein",
    definition:
      "Typing `/name` in the composer loads that skill for the message, with the rest of the message as what to apply it to. `/goal` starts a goal.",
  },
  {
    id: "sleep",
    term: "Sleep",
    kind: "outrein",
    aka: ["Sleep mode", "Dream mode", "Dreaming"],
    definition:
      "Outrein's overnight memory, also called dreaming. While it sleeps it reads recent chats, files project facts into wikis you've turned on and leaves memory changes for [Morning review](#morning-review). On command, on a schedule or when you're away. See [Sleep and dreaming](/docs/sleep).",
  },
  {
    id: "subagent",
    term: "Subagent",
    kind: "outrein",
    aka: ["delegate"],
    definition:
      "A helper the model hands a self-contained task with the `delegate` tool. It starts with a clean context and its own tools and model, and only its final report comes back. Two come built in: `explorer` and `worker`.",
  },
  {
    id: "suggested-next-step",
    term: "Suggested next step",
    kind: "outrein",
    definition:
      "A built-in turn-stop hook: when a turn ends, a model writes the message you'd most likely send next and shows it in the empty composer. Tab fills it in. Nothing is sent on its own. Off by default.",
  },
  {
    id: "thread",
    term: "Thread",
    kind: "outrein",
    definition:
      "A project's piece of work: a chat with a brief, a state and a short report when it stops. In a git project each thread works on its own `outrein/…` branch and waits for you to merge or discard. One runs at a time and the rest queue. See [Threads](/docs/projects#threads).",
  },
  {
    id: "token-lens",
    term: "Token lens",
    kind: "outrein",
    definition:
      "Reading a reply token by token. A faint token was nearly certain. A heavy underline is where the model hesitated. Click one to see the alternatives it weighed. Uses the server's [log probabilities](#logprobs).",
  },
  {
    id: "wiki",
    term: "Wiki",
    kind: "outrein",
    aka: ["Project wiki"],
    definition:
      "A project's Markdown pages that the model reads before it works and keeps current with `wiki_read`, `wiki_search` and `wiki_write`. After Andrej Karpathy's LLM wiki. See [The wiki](/docs/projects#the-wiki).",
  },
  {
    id: "working-style",
    term: "Working style",
    kind: "outrein",
    definition:
      "Three dials on a project that decide how much the [project chat](#project-chat) and its threads do without asking: Check in with me, Start new threads and Updates.",
  },
  {
    id: "worktree",
    term: "Worktree",
    kind: "outrein",
    definition:
      "A second checkout of a git repository on its own branch. Goals and threads work in one under the app's data folder, so your checkout isn't touched until you merge.",
  },

  // ---------- Local models ----------
  {
    id: "apple-silicon",
    term: "Apple silicon and unified memory",
    kind: "local",
    definition:
      "M-series Macs share one pool of memory between the CPU and GPU, so a model's weights and cache come out of the same memory as everything else. That memory, not a separate graphics card, decides which models fit.",
  },
  {
    id: "base-model",
    term: "Base model",
    kind: "local",
    definition:
      "A model trained only to continue text, before any instruction tuning. Most chat and coding models are [fine-tunes](#fine-tune) of one. The [Family](#family) graph shows these links.",
  },
  {
    id: "chat-template",
    term: "Chat template",
    kind: "local",
    definition:
      "The exact text format a model was trained on to tell system, user, assistant and tool turns apart. The server applies it. A wrong template is a common reason a model rambles or ignores tools. Model pages show it.",
  },
  {
    id: "context-window",
    term: "Context window",
    kind: "local",
    aka: ["num_ctx", "Context length"],
    definition:
      "How many [tokens](#token) a model can see at once: the system prompt, tools, the chat so far and the reply. Outrein stores it per model, scales every prompt layer to it and compacts older tool output to fit. A bigger window takes more memory for the [KV cache](#kv-cache).",
  },
  {
    id: "embedding-model",
    term: "Embedding model",
    kind: "local",
    definition:
      "A model that turns text into a vector of numbers, so similar text lands close together. Outrein uses one from Ollama for `search_code` and, optionally, to spot repeated facts during Sleep. `nomic-embed-text` is a common pick.",
  },
  {
    id: "fine-tune",
    term: "Fine-tune",
    kind: "local",
    definition: "A model trained further from a [base model](#base-model) for a job, such as following instructions, coding or calling tools.",
  },
  {
    id: "gguf",
    term: "GGUF",
    kind: "local",
    definition:
      "The single-file model format llama.cpp uses, and so Ollama and LM Studio. One GGUF holds the weights at one [quantization](#quantization) plus the metadata to run them. A Hugging Face repo with only the original weights has no GGUF, and Outrein suggests GGUF versions instead of a pull that can't work.",
  },
  {
    id: "hugging-face",
    term: "Hugging Face",
    kind: "local",
    aka: ["The Hub"],
    definition:
      "The main place open-weight models are published. Outrein reads model cards, configs and file lists from it for Models, the [Family](#family) graph and the [release feed](/docs/discovery).",
  },
  {
    id: "instruct",
    term: "Instruct model",
    kind: "local",
    definition: "A [fine-tune](#fine-tune) trained to follow instructions and chat. What you want for an agent, as opposed to a [base model](#base-model).",
  },
  {
    id: "keep-alive",
    term: "Keep alive",
    kind: "local",
    aka: ["keep_alive"],
    definition:
      "How long Ollama keeps a model in memory after its last request. Outrein sends 15 minutes by default. Settings › Models changes it, and the menu bar can unload every model at once.",
  },
  {
    id: "kv-cache",
    term: "KV cache",
    kind: "local",
    definition:
      "The memory a model keeps for every token in its context so it doesn't recompute them. It grows with the [context window](#context-window), which is why a long window needs more memory than the weights alone.",
  },
  {
    id: "llama-cpp",
    term: "llama.cpp",
    kind: "local",
    definition:
      "The C/C++ inference engine behind GGUF. Outrein ships its `llama-server` as the [built-in engine](/docs/model-servers#built-in-engine), and can also use a `llama-server` you run as a custom server.",
  },
  {
    id: "lm-studio",
    term: "LM Studio",
    kind: "local",
    definition:
      "A desktop app to download and run models, with a local OpenAI-compatible server. Outrein looks for it at `http://localhost:1234/v1`. See [Model servers](/docs/model-servers#lm-studio).",
  },
  {
    id: "logprobs",
    term: "Log probabilities",
    kind: "local",
    aka: ["logprobs"],
    definition:
      "How likely the model thought each token was, and its top alternatives. The [token lens](#token-lens) draws them. Ollama sends them since 0.12.11, as do OpenAI-compatible servers that support the fields.",
  },
  {
    id: "lora",
    term: "LoRA and adapters",
    kind: "local",
    definition: "Small trained add-ons that change a model's behaviour without retraining all its weights. They show up in the [Family](#family) graph as adapters.",
  },
  {
    id: "lost-in-the-middle",
    term: "Lost in the middle",
    kind: "local",
    definition:
      "Models tend to recall facts at the start and end of a long prompt better than facts in the middle. The [recall map](#recall-map) shows how much that holds for a model on your Mac.",
  },
  {
    id: "merge",
    term: "Merge",
    kind: "local",
    definition:
      "A model made by combining the weights of two or more models rather than training. Outrein's release feed doesn't feature merges.",
  },
  {
    id: "mlx",
    term: "MLX",
    kind: "local",
    definition:
      "Apple's machine-learning framework for Apple silicon. `mlx_lm.server` serves MLX models over the OpenAI-compatible API, and Outrein looks for it at `http://localhost:8080/v1`. See [Model servers](/docs/model-servers#mlx).",
  },
  {
    id: "moe",
    term: "Mixture of experts",
    kind: "local",
    aka: ["MoE"],
    definition:
      "A model with many expert sub-networks where only a few run for each token, written like 30B-A3B: 30 billion parameters, about 3 billion active. It's fast for its size, but all of it still has to fit in memory.",
  },
  {
    id: "num-predict",
    term: "Max tokens",
    kind: "local",
    aka: ["num_predict", "max_tokens"],
    definition: "The most tokens a reply may have. Outrein stores it per model and sends it as `num_predict` to Ollama and `max_tokens` to OpenAI-compatible servers.",
  },
  {
    id: "ollama",
    term: "Ollama",
    kind: "local",
    definition:
      "A popular way to run open models on a Mac, with its own model library and API at `http://localhost:11434`. Outrein finds it on its own. See [Model servers](/docs/model-servers#ollama).",
  },
  {
    id: "omlx",
    term: "oMLX",
    kind: "local",
    definition:
      "An MLX inference server for Apple silicon with an OpenAI-compatible API, by default at `http://localhost:8000/v1`. Add it in Outrein as an OpenAI-compatible server. See [Model servers](/docs/model-servers#omlx).",
  },
  {
    id: "open-weights",
    term: "Open weights",
    kind: "local",
    definition:
      "A model whose trained weights are published for anyone to download and run. The license still decides what you may do with it, and model pages show it.",
  },
  {
    id: "openai-compatible",
    term: "OpenAI-compatible API",
    kind: "local",
    definition:
      "The `/v1/models` and `/v1/chat/completions` endpoints most local servers copy. LM Studio, MLX, oMLX, llama.cpp and vLLM all speak it, so Outrein can use any of them.",
  },
  {
    id: "parameters",
    term: "Parameters",
    kind: "local",
    aka: ["7B", "Model size"],
    definition:
      "The number of weights in a model, written like 8B for eight billion. More parameters usually means a more capable model, more memory and slower replies.",
  },
  {
    id: "perplexity",
    term: "Perplexity",
    kind: "local",
    definition: "A measure of how surprised a model was by a text. Lower means more confident. The token lens shows an estimate for a reply.",
  },
  {
    id: "prompt-tool-calling",
    term: "Tool calling",
    kind: "local",
    aka: ["Function calling", "Native tools", "Prompt tools"],
    definition:
      "A model asking the harness to run a tool by writing a structured call. Native means the API carries the tools. Prompt means the tools are described in the system prompt and `<tool_call>` blocks are read from the reply. Outrein's Auto starts native and switches a model to Prompt if it has no tool support.",
  },
  {
    id: "quantization",
    term: "Quantization",
    kind: "local",
    definition:
      "Storing weights with fewer bits so a model takes less memory and runs faster, at some cost in quality. Names like Q4_K_M, Q8_0, 4-bit or nvfp4 say how. Model pages and the leaderboard show each model's quantization.",
  },
  {
    id: "q4-k-m",
    term: "Q4_K_M",
    kind: "local",
    definition:
      "A common GGUF [quantization](#quantization) at a little under 5 bits a weight that keeps most of a model's quality. Outrein's release feed checks fit at Q4_K_M.",
  },
  {
    id: "reasoning",
    term: "Reasoning model",
    kind: "local",
    aka: ["Thinking", "<think>"],
    definition:
      "A model that writes its working before the answer, often inside `<think>` blocks. Outrein folds that text in the chat and leaves it out of the next request. Thinking can be turned on or off per model where the server allows.",
  },
  {
    id: "safetensors",
    term: "Safetensors",
    kind: "local",
    definition: "The usual file format for original, unquantized weights on Hugging Face. MLX and vLLM read it. Ollama needs a GGUF instead.",
  },
  {
    id: "sampling",
    term: "Sampling",
    kind: "local",
    aka: ["Temperature", "top_p", "top_k", "Seed"],
    definition:
      "How the next token is picked. Temperature adds randomness, top_p and top_k limit the choices, and a seed makes runs repeatable on the same setup. Outrein stores these per model and leaves empty ones to the server's default.",
  },
  {
    id: "structured-output",
    term: "Structured output",
    kind: "local",
    aka: ["JSON mode"],
    definition:
      "Asking a server to make a reply match a JSON schema. Outrein uses it where the server supports it, and repairs or falls back when a model still answers in prose.",
  },
  {
    id: "system-prompt",
    term: "System prompt",
    kind: "local",
    definition:
      "Instructions sent ahead of the chat. Outrein builds it from your profile, memories, project brief and instructions, `AGENTS.md` or `OUTREIN.md`, a repository map and the skills list, each within its share of the window.",
  },
  {
    id: "token",
    term: "Token",
    kind: "local",
    definition: "The unit a model reads and writes: a word, part of a word or a symbol. English averages about four characters a token.",
  },
  {
    id: "tokens-per-second",
    term: "Tokens per second",
    kind: "local",
    definition: "How fast a model writes its reply. The leaderboard keeps it for each model and quantization you've run on this Mac.",
  },
  {
    id: "ttft",
    term: "Time to first token",
    kind: "local",
    aka: ["TTFT", "Prompt evaluation", "Prefill"],
    definition:
      "The wait before a reply starts: loading the model if needed, then reading the whole prompt. Long prompts make it grow. The leaderboard shows it.",
  },
  {
    id: "truncation",
    term: "Truncation",
    kind: "local",
    definition:
      "When a prompt is longer than the context window, the server drops the front of it. Outrein says Truncated on the model pill when Ollama did that, and compacts older tool output to avoid it.",
  },
  {
    id: "vision-model",
    term: "Vision model",
    kind: "local",
    aka: ["VLM"],
    definition:
      "A model that reads images as well as text. Ollama's capability list, or the model's name on other servers, tells Outrein which models can see. A model that can't is told so before anything is sent.",
  },
  {
    id: "vllm",
    term: "vLLM",
    kind: "local",
    definition: "A high-throughput inference server with an OpenAI-compatible API, mostly run on Linux GPUs. Outrein can use one as a custom server.",
  },
  {
    id: "vram",
    term: "VRAM budget",
    kind: "local",
    aka: ["Memory budget"],
    definition:
      "How much memory models may use. Outrein detects it or takes a number in Settings › Models, and the model picker says whether a model fits, is tight or may spill to the CPU.",
  },
];

/** A definition without its Markdown, for search. */
export function plainDefinition(def: string): string {
  return def.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/`/g, "");
}
