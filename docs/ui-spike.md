# UI spike: OpenHarness as a daily driver

Status: approved 2026-12-13 as "day-one list, one PR at a time". Item 1 (chat-first
shell and the Lab switch) shipped in PR #51. Item 2 (edit, retry, branch)
shipped in PR #52. Item 3 (rendering) shipped in PR #53. Item 4 (find anything)
shipped in PR #54. Item 5 (attachments) shipped in PR #55. Item 6 (composer
modes: Chat, Plan, Goal; Chat keeps its tools) shipped in PR #56. Item 7
(Settings regrouped into General, Models, Agent & Tools, Servers & Search, Images
and Advanced, plus a first-run welcome that suggests a model by this Mac's
memory and downloads it with progress) shipped in PR #57, which completes the
day-one list. Next, by Michael's pick: Quick Ask and the menu bar icon (item 8)
shipped in PR #58, Projects (item 9) in PR #59, and assistants with memory
(item 10: profiles renamed Assistants with icons, About you, and memories a
model suggests and you approve) shipped in PR #60. The artifacts panel
(item 11: Preview and Code for files the chat made and long code blocks, with
versions rebuilt from the chat's edits) is built, which finishes the list.
Mockups are static HTML
in [`docs/ui-spike/mockups.html`](ui-spike/mockups.html) (open with `?s=chat`,
`?s=chat&pro=1`, `?s=artifact`, `?s=quick`, `?s=settings`, `?s=onboard`).

## The goal

OpenHarness should feel like Claude desktop, ChatGPT or Cursor the moment it
opens: a chat you can start in one keystroke, that can also act as an agent on
your files. The research and teaching side (Explore, Compare, Test/Lab, Runs,
Lessons, bake-offs, token views, cards) stays, but behind one switch:
**Settings › General › Show Lab and learning**, off by default.

## What the app does today (audit)

| Area | Today | Gap vs pro apps |
|---|---|---|
| Launch | Opens on **Explore** (model catalog). Chat is the 5th nav item (⌘5). | Pro apps open on a new chat or your last chat. |
| Sidebar | Five research sections on top, then Learn, then "Recent" which mixes runs and probes. The chat list only appears inside Chat. No New Chat button (⌘N only). | One list of chats with New Chat, search, pinned, projects, date groups. |
| Replies | Each reply carries a **Tokens** toggle and "See how this run worked" / "Try another model" links. Copy reply exists. | No edit-and-resend, no regenerate, no branch arrows, no stats line. Teaching chrome on every reply. |
| Rendering | GFM markdown, code blocks with language label and Copy. | No syntax highlighting, no LaTeX, no Mermaid, no "open in panel". |
| Attachments | Images only (vision models). Drag-drop onto composer. | PDFs, text, code files, folders; paste; drop anywhere on the window. |
| Search | Sidebar filters **titles** only. | Full-text across messages, jump to the hit. |
| Organisation | Date groups, rename, delete, export. | Pin, archive, projects (folder + instructions + files). |
| Titles | First 8 words of the prompt. | Short model-written title after the first reply. |
| Model choice | Toolbar pill and ⇧⌘M, good. | Favourites, capability badges (tools, vision, context), per-chat sticky, "retry with another model". |
| Agent | Excellent depth: step trace, approvals (Return/Esc), plan mode, goals, hooks, rules, subagents, skills, folders, images, web search. | The trace is long by default. No "running in background" state in the sidebar, no notification on finish, no Chat/Agent/Plan switch in the composer (tools on/off is ⇧⌘T). |
| Personas | Profiles (system prompt, fast/heavy model, verify command, review edits). | Named "Assistants" with an icon, picked from the composer. Global "About you" instructions. Memory. |
| Settings | 9 technical sections (Models, Tools, MCP, Hooks, Subagents, Skills, Images, Cost, …). No General page. | General page first (default model, send key, appearance, shortcuts, the Lab switch). Advanced items grouped. |
| macOS reach | Menu bar menus, ⌘K palette. | Global hotkey Quick Ask panel, menu bar icon, notifications, Services/Share menu. |
| First run | Lands on Explore. | Detect backends, recommend a model that fits RAM, pull with progress, sample prompts. |

Screenshots of today: [`current-launch.png`](ui-spike/current-launch.png),
[`current-chat.png`](ui-spike/current-chat.png).

## The new shape

![Chat, Simple mode](ui-spike/chat.png)

1. **Sidebar is chats.** New chat (⌘N), search everything (⇧⌘F), Pinned,
   Projects, then Today / Yesterday / Previous 7 days. A spinner marks a chat
   whose agent is still working, a dot marks one that finished while you were
   elsewhere.
2. **Model switcher** in the toolbar with capability badges (tools, vision,
   context size). Each chat remembers its model.
3. **Agent work collapses** to one line: "Worked for 41s · read 3 files,
   edited 2, ran tests". Click to expand the full step trace we already have.
   Approvals still appear inline and expanded.
4. **Reply actions**: Copy, Retry (⌘R, or pick another model), Branch, and
   ‹ 2 / 2 › to move between versions. User messages get Edit (resends from
   there as a new branch). A quiet stats line: time, tok/s, tokens.
5. **Composer**: attach (files, PDFs, images, folders), **Chat / Agent / Plan**
   switch (replaces the hidden tools toggle and plan-mode setting), folder,
   assistant, web search, a small context meter, dictation, send.

With **Show Lab and learning** on, a "Lab" group appears at the bottom of the
sidebar (Models, Compare, Test & probes, Runs, Lessons, same shortcuts as today)
and replies get the Tokens toggle and run-inspector links back (6):

![Chat, Pro mode](ui-spike/chat-pro.png)

### Artifacts panel

Files the agent writes (HTML, SVG, Markdown, code, images) and long code blocks
open in a right-hand panel with Preview / Code tabs and versions. HTML renders
in a sandboxed iframe. Builds on the scratch workspace and the write-file
preview we already have.

![Artifact panel](ui-spike/artifact.png)

### Quick Ask

⌥Space anywhere opens a floating panel that answers with a small fast model.
⌘↩ moves the exchange into a full chat. A menu bar icon shows running agent
chats and lets you jump back in.

![Quick Ask](ui-spike/quick-ask.png)

### Settings

General comes first and holds the switch. Sections regroup into General,
Models, Assistants, Memory, Agent & tools, Servers & Search (MCP, web search),
Images, Shortcuts, Advanced (hooks, rules, subagents, cost).

![Settings General](ui-spike/settings.png)

### First run

Find the backends, recommend a model that fits this Mac's memory, pull it with
progress, offer a few starter prompts, land in a new chat.

![Onboarding](ui-spike/onboarding.png)

## What "Show Lab and learning" hides

Hidden when off (nothing is deleted, data and settings stay):

- Sidebar: Explore, Compare, Test, Runs, Learn/Lessons, the runs/probes "Recent" list.
- Replies: Tokens toggle, "See how this run worked", "Try another model" bridge.
- Palette and menus: Go › Explore/Compare/Test/Lab/Runs/Lessons, Model Bake-off,
  cards, leaderboard. The palette offers "Show Lab and learning" instead.
- ⌘1-⌘4 shortcuts (⌘1-⌘9 switch to pinned chats instead, like browser tabs).

Kept either way, because they are what makes this an agent: tools and
approvals, plan mode, goals, skills and /slash, MCP, subagents, hooks, rules,
folders, scratch, image generation, web search, export.

Model management moves to Settings › Models plus "Get more models…" at the
bottom of the model switcher, so Simple mode can still install models without
the Explore page.

## Priorities

### Day one (the daily driver)

Each item is one PR, in this order. Rough sizes in brackets.

1. **Chat-first shell and the Lab switch** (M). `ui_lab` setting, a
   `useFeatures()` context, sidebar rebuilt around chats with a New Chat
   button, launch into the last chat or a new one, Lab group, reply bridges
   gated, menu bar items rebuilt on toggle (`menu.rs`). No migration.
2. **Edit, retry, branch** (L). Messages get a parent link (migration v23,
   `messages.parent_id` + active-branch pointer on the conversation). Edit a
   user message, Retry (same or other model, ⌘R), ‹ n / m › navigator, Branch
   into a new chat (reuses `fork.rs`). Stats line.
3. **Rendering** (S). Syntax highlighting (Shiki, lazy-loaded), KaTeX math,
   Mermaid diagrams, collapsible reasoning for thinking models, smooth
   streaming (render at most once per frame, keep scroll pinned).
4. **Find anything** (M). SQLite FTS5 over messages (migration v24), ⇧⌘F
   global search with snippets, ⌘F in-chat find, pin and archive, model-written
   titles (small model, after the first reply, off with a setting).
5. **Attachments** (M). Drop anywhere, paste, PDF and text/code files
   (text extracted in Rust, shown as chips, sent as context with page/line
   refs), folders attach as a project folder.
6. **Composer modes** (S). Chat / Agent / Plan switch, ⇧⌘T and plan-first fold
   into it; collapsed agent trace by default; busy/done marks in the sidebar;
   macOS notification when an agent finishes in the background.
7. **Settings General + onboarding** (M). Settings regrouped, General page,
   first-run flow with RAM-aware recommendation and pull progress.

### Next

8. **Quick Ask + menu bar** (M). `tauri-plugin-global-shortcut`, tray icon,
   small always-on-top panel window.
9. **Projects** (L). A project = folder + instructions + pinned files + default
   assistant/model; chats live inside it. Merges today's workspace folder and
   profile ideas into one thing people already understand from Claude and
   ChatGPT.
10. **Assistants, custom instructions and memory** (M). Profiles renamed to
    Assistants with icon and picker; a global "About you"; memories the model
    proposes and you approve, listed and editable in Settings › Memory.
11. **Artifacts panel** (M). Preview/Code/versions for files and long code.

### Later

Voice in/out, share as HTML/PDF, multi-window and tabs, themes and font size,
iCloud sync of chats, Services menu ("Ask OpenHarness about selection").

## Open questions

- Should the Lab switch default to **off** for you too, or on until you have
  lived with Simple mode for a while? (Proposal: off, one click to bring it back.)
- Chat / Agent / Plan: should Chat mean "no tools at all"? Decided 2026-12-13:
  no. Chat keeps its tools; the switch is **Chat · Plan · Goal**, and Tools off
  lives in the composer's options for models that can't call tools.
- Shiki adds about 1 MB lazy-loaded. Acceptable? (Alternative: highlight.js,
  smaller, less accurate.)
