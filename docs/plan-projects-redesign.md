# Plan: Projects, redesigned

**Status:** Approved 2026-12-15. Phase 0 built (`budget.rs`, `usage.rs`, migration v30, context meter). Phase 1 built (`brief.rs`, `starters.rs`, migration v31). Phase 2 built (`threads.rs`, migration v32).
**Owner:** Michael Lynn
**Date:** 2026-12-15
**Inspiration:** Anthropic, "Projects, redesigned" (claude.com/resources/articles/projects-redesigned)
**Builds on:** Projects (#59), memory (#60), artifacts panel (#61), Goal mode (#46, #62, #63), subagents (#32), git worktrees (#36), context window and summaries (#65), project wiki (#69), Sleep mode and the facts graph (#70, #71), new-project dialog (#72), chat status on the project page (#73)

---

## 1. Summary

Today an OpenHarness project is a folder of chats with shared settings: a name, instructions, a folder, a model, some files and, if you turn it on, a wiki. You still do all the managing. You start each chat, decide what goes where, and carry what one chat learned into the next.

Claude's redesigned projects flip that. You give a project a **goal**, and the project runs the work: a **coordinator** you talk to in one project chat, **threads** that each do one piece, a **shared memory** that every thread reads and adds to, and a **library** of everything added and made.

This plan brings that shape to OpenHarness, with one hard constraint the article doesn't have: our models are local. A 32k-token window, one big model in RAM at a time, and 10 to 60 tokens a second change almost every design choice. The short version:

- **Adopt** goal-first setup, the project chat with a coordinator, threads with status, shared project memory, the library, working-style dials and per-project usage.
- **Adapt** for small windows: the coordinator never reads transcripts, only one-paragraph thread cards; project knowledge is a short **brief** plus retrieval, never "paste every file"; threads run **one at a time by default**, in a queue, because the Mac can only hold one big model.
- **Skip** cloud sessions, phone steering and multi-user sharing for now.

Five phases, each a PR or two, each useful on its own (§9).

## 2. What the article describes

Read on 2026-12-15. The article is short; this is all of it that matters for us.

| Idea | What it means in Claude |
|---|---|
| Goal-first setup | You pick a goal and a repo or other context. Claude suggests work it can start right away. |
| Coordinator and threads | A project has a coordinator that directs work and threads that do it. You brief it "like a chief of staff" and it routes work to new or existing threads. |
| One place to steer | You follow and guide everything from the main project chat, or open a thread to steer the details. |
| Threads are isolated | Each thread is its own session on its own branch and copy of the repo. Overlaps become ordinary merge conflicts. Threads can split work further with subagents. |
| Real output | With a repo, threads open pull requests and run tests. With documents, they read and draft. |
| Shared memory | Every thread adds to and draws from one project memory: a moved date, a dropped feature, who to ask before touching a system. |
| Working style | Claude learns how you work and talk. You can set how often it checks in, how often it starts new threads, and how detailed its updates are. |
| Library | Files you add and artifacts Claude makes collect in one place, so new work builds on old. |
| Usage and models | Per-project usage. You choose model and effort for the coordinator and for worker threads. |
| Keeps going | Work continues after you step away, and you can steer from your phone. |

## 3. What OpenHarness projects do today

| Piece | Where | What it does | Gap against §2 |
|---|---|---|---|
| Project record | `projects.rs`, migration v26 | Name, instructions (8k chars), folder, model, up to 20 files | No goal. Nothing about how the person likes to work. |
| New-project dialog | `NewProjectDialog.tsx` (#72) | Name, "what is this project about", folder. The about text seeds instructions and `pages/overview.md` | Close to goal-first, but it asks *what it is*, not *what we're trying to get done*, and suggests nothing. |
| Project page | `ProjectView.tsx` (#59, #73) | Chat list with Working… and New reply marks; cards for instructions, files, folder, model, wiki | A settings page with a list. No place to talk to the project as a whole. |
| Prompt | `projects::prompt`, `agent.rs` | Instructions plus **every file pasted in**, up to 60,000 chars (~15k tokens), ahead of the assistant prompt | On a 32k window, files alone can take half the room before tools (~4.7k tokens) and the chat. |
| Project wiki | `wiki.rs` (#69) | SCHEMA, index, log, pages, sources. `wiki_read`, `wiki_search`, `wiki_write`. Off until turned on | This is already the right kind of shared memory: an index plus pages read on demand. It's opt-in and separate from files and instructions. |
| Sleep facts | `facts.rs`, `night.rs` (#70, #71) | Nightly digest of chats into facts with sources, confidence, fade and file-hash recheck; files them into the wiki | Shared memory that updates itself, but only at night and only into the wiki. |
| Personal memory | `memory.rs` (#60) | About you, style, memories (6k chars) in every chat | Global, not per project. The article's "working style" is partly here already. |
| Goal mode | `goal.rs` (#46) | One objective plus a check command; unattended turns in a worktree on an `openharness/goal-…` branch until the check passes | This is our **thread** already: isolated branch, runs while you're away, proves it's done. |
| Subagents | `subagent.rs` (#32) | `delegate` hands a brief to a clean-context helper; only its final reply comes back | The pattern a coordinator needs: brief in, short report out. |
| Artifacts | `ArtifactPanel.tsx` (#61) | Files a chat wrote, with versions | Per chat. Nothing collects them per project. |
| Usage | Headless `run` reports usage and seconds (#67) | Per run | Nothing per project in the app. |

The good news: most of the engine exists. Goal runs are threads, `delegate` is the brief-and-report contract, the wiki and facts graph are shared memory, worktrees isolate work. What's missing is the **shape**: a goal on the project, a project chat that routes, a thread list with state, one memory instead of three, and a library.

## 4. Adopt, adapt, skip

| Idea | Decision | Why |
|---|---|---|
| Goal-first setup with suggested first work | **Adopt** | Cheap, and it fixes the blank-page problem. Our dialog is one field away. |
| Project chat with a coordinator | **Adopt, adapted** | Coordinator reads thread *cards*, never thread transcripts (§6.2). |
| Threads with state (working, needs you, ready for review, done, failed) | **Adopt** | We already track running chats and goals; this names and shows them. |
| Thread on its own branch and worktree | **Adopt** | `git.rs` and Goal mode already do it. Make it the default for code threads. |
| Parallel threads | **Adapt** | One at a time by default, queued. Parallel only for small models when RAM allows (§6.4). |
| Shared project memory | **Adopt, adapted** | One memory = brief (always in prompt) + wiki pages (on demand) + facts (provenance). Written live by threads, tidied by Sleep. |
| Working-style dials | **Adopt** | Three dials map straight onto existing behaviour (§5.5). |
| Library of files and artifacts | **Adopt, adapted** | Files are indexed and retrieved, not pasted (§6.3). |
| Per-project usage, model and effort per role | **Adopt** | Map to coordinator model and worker model, like profiles' fast/heavy. Usage = tokens and *time*, since local tokens are free and time isn't. |
| Keeps working when you step away | **Already have** | Goal mode, unattended policy, notifications (#56), menu bar (#58). |
| Steer from your phone | **Skip for now** | Needs a relay server; against the local-only stance. Revisit with iCloud sync. |
| Cloud sessions, sharing with others | **Skip** | Not who OpenHarness is for. |

## 5. Experience

### 5.1 Creating a project: goal first

The New Project dialog (#72) keeps its three fields and changes the second one's question:

1. **Name.**
2. **What are you trying to get done?** (the goal) A sentence or a paragraph. The old "about" text becomes this. Example: "Ship a Breakout clone with 5 levels, sound and a high-score table that I can play in the browser."
3. **Where's the work?** Folder (optional), as today.

On **Create**, before the project page opens, a short call with the project's model reads the goal plus a quick look at the folder (the repo map from `repo_map.rs`, `package.json` scripts, README head) and returns:

- a one-paragraph **brief** (§5.4) to start the project memory,
- a **check command** if one is obvious (`npm test`, `cargo test`, `npm run build`),
- **two or three starter threads**, each a title and a one-line brief, e.g. "Map the codebase and write the overview page", "Get `npm test` passing", "Add the high-score table".

The project page shows the starters as cards with **Start**, **Edit** and **Dismiss**. Nothing starts on its own. This is a short structured call (JSON out, no tools), so it works on the 9B models too; if it fails, the page opens with an empty starter list and the goal as the brief.

### 5.2 The project page becomes the project chat

Today's project page is a list of chats and four settings cards. The redesign makes it a conversation with the project, with everything else around it:

```
┌ Breakout Game ──────────────────────────────────────── ⋯ ┐
│ Goal: Ship a Breakout clone with 5 levels…     [Edit]     │
├──────────────────────────────────┬────────────────────────┤
│  Project chat (coordinator)      │  Threads               │
│                                  │  ● Add high scores  ▸  │
│  You: the ball sticks to the     │    working · step 12   │
│  paddle on level 3, and I want   │  ◐ Fix paddle stick    │
│  sound effects                   │    queued              │
│                                  │  ✓ Map the codebase    │
│  Coordinator: Two jobs. I've     │    done · 4 min        │
│  queued "Fix paddle stick on     │  ! Get tests passing   │
│  level 3" behind the high-score  │    needs you           │
│  thread, and I'll start "Add     │────────────────────────│
│  sound effects" after that.      │  Memory · Library ·    │
│  [Run now instead] [Edit brief]  │  Settings · Usage      │
│                                  │                        │
│  [ Brief the project…        ↵ ] │                        │
└──────────────────────────────────┴────────────────────────┘
```

- **Left: the project chat.** You talk to the project the way you talk to a lead. The coordinator answers questions from project memory, routes new work to threads, and posts a short line when a thread finishes or needs you.
- **Right: threads.** Each thread is a chat (or a Goal run) with a state: *queued, working, needs you, ready for review, done, failed, stopped*. Click to open it full-size and steer it directly, as today.
- **Below the threads: Memory, Library, Settings, Usage** as tabs or sheets. Instructions, folder and model move into Settings; the wiki card becomes Memory.
- Ordinary project chats still exist. **New Chat** in a project makes a thread with no brief, so nothing you do today goes away.

### 5.3 Threads

A thread is a conversation with `project_id` set plus four things it doesn't have today:

| Field | Purpose |
|---|---|
| `brief` | What the coordinator (or you) asked it to do, in a paragraph. It's the thread's first user message. |
| `state` | queued, working, needs_you, review, done, failed, stopped |
| `report` | Its last word, written by the thread when it stops: done, what's left, what you need to know. ≤ 120 words. This is what the coordinator reads. |
| `kind` | `chat` (agent turns you can watch and steer) or `goal` (a Goal run with a check command) |

A code thread works in its own worktree on an `openharness/thread-…` branch, exactly like Goal mode. When it's done, the thread card shows the diff with **Merge into my branch**, **Open PR** (if `gh` is set up) and **Discard**. A merge conflict shows as a conflict and opens a thread to resolve it; it's never auto-resolved.

The report comes from the step-limit summary we already ask for (#64: Done / Left to do / Next), so threads get it for free.

### 5.4 One project memory

Today a project has three overlapping places for knowledge: instructions, files, and the wiki (plus Sleep's facts behind the wiki). The redesign presents **one Memory** with three layers, and each layer has a token budget (§6.1):

1. **Brief** (always in the prompt). The goal, current status, key decisions and the few facts every thread must know: where the code is, how to test, what not to touch. Plain Markdown, ≤ 1,500 tokens. This is what the article's examples ("a moved release date, a dropped feature, who to consult") are. It's `pages/brief.md` in the wiki, so it gets the wiki's log and undo.
2. **Pages** (on demand). The wiki as it is today: index in the prompt, pages read with `wiki_read` and `wiki_search`. The wiki becomes **on for every project** (today it's opt-in).
3. **Facts** (provenance). Sleep's `sleep_facts` stay the evidence behind pages and brief lines: source chats, confidence, file hashes, fade. The Memory tab shows "from 3 chats, last seen 2 days ago" next to a line.

**Who writes it:**
- **Threads, live.** When a thread stops, the harness asks it one more short question: "What did you learn that a future thread in this project must know? Reply with at most three lines, or NONE." The lines go through Sleep's verify stage (checked against the thread's own messages) and land on the brief under "Recent", with a source link. This is the article's "every thread adds to the memory", and it doesn't wait for a night.
- **Sleep, nightly.** Consolidates "Recent" into the right brief section or a page, merges duplicates, rechecks against changed files, and fades what nobody has used. Night already does most of this (#71).
- **You**, by editing the brief or a page, or saying "remember that…" in the project chat. Your edits are never rewritten, as today.

Instructions stay as their own field (they're rules, not knowledge) and keep their place in the prompt. Project files move to the Library (§5.6).

### 5.5 Working style

Three dials in project Settings, each mapped to behaviour we already have. Defaults in **bold**.

| Dial | Options | What it changes |
|---|---|---|
| Check in with me | Rarely · **When it matters** · Often | Thread ask policy: Rarely = unattended `edits apply`, ask only for outside-folder and network; When it matters = today's defaults; Often = plan mode first (#28) and ask on every edit |
| Start new threads | Only when I ask · **When it helps** · Freely | Whether the coordinator may queue a thread without asking. "Only when I ask" makes it propose with a Start button instead |
| Updates | Brief · **Normal** · Detailed | Coordinator report length and whether it posts on every thread state change or only done/needs-you |

The person's global "style" note in memory (#60) stays global. These dials are per project because a throwaway experiment and a real codebase want different check-in levels.

### 5.6 Library

One place per project for:

- **Files you add** (today's project files, PDFs and text, same `attach.rs` extraction),
- **Things threads made**: files written (from the artifacts panel's history, #61), images from the image engine, Goal diffs, exported transcripts,
- **Wiki sources** (`sources/` today).

Each item shows where it came from (you, or which thread) and when. **Files are no longer pasted whole into every prompt.** They're indexed (chunked and embedded, reusing `index.rs`, which already embeds with Ollama) and a thread gets them three ways: their names and one-line summaries in the prompt, a `library_search` tool, and `read_file` on the item. A file you pin is pasted in full, inside the pinned budget (§6.1). That keeps today's "the model just knows my spec" for the one or two files that need it.

### 5.7 Usage, models and effort

Project Settings gets a **Models** section:

- **Coordinator model.** Small and fast by default (the assistant's fast model, e.g. a 4B–9B). It reads cards and writes routing decisions, which small models handle well with structured output.
- **Thread model.** The project model as today (e.g. qwen4), with an optional "heavy" override for Goal threads.
- **Effort.** Mapped to what we control: thinking on or off (`think.rs`), step limit, and verify retries.

**Usage** shows per project, per thread and per week: model time (the real cost locally), tokens in and out, and wall-clock time, with the slowest threads first. Per-turn numbers already come back from the backends (headless reports them since #67); this stores them per message and sums them.

## 6. Local models: what changes

This is the section the article doesn't need and we do.

### 6.1 A prompt budget scaled to the window

Today the pieces are capped in characters, independently: memory 6k, instructions 8k, files 60k, plus the wiki schema and index, the Sleep note, tools (~4.7k tokens) and the assistant prompt. On an 8k window that's already over; on 32k the files cap alone is about half.

Replace the fixed caps with one **context plan** computed from the real window (`context.rs` knows it since #65):

| Layer | Share of window | At 8k | At 32k | At 128k |
|---|---|---|---|---|
| Tools and harness notes | measured | ~4.7k | ~4.7k | ~4.7k |
| Personal memory | 5%, cap 4k | 400 | 1.6k | 4k |
| Project instructions | 5%, cap 2k | 400 | 1.6k | 2k |
| Project brief | 5% | 400 | 1.5k (cap) | 1.5k (cap) |
| Wiki index + library list | 5%, cap 3k | 400 | 1.6k | 3k |
| Project files (pinned files from Phase 4) | 10%, cap 15k | 800 | 3.2k | 13k |
| Chat, tool results, reply | the rest, at least 50% | ~0 ⚠ | ~18k | ~100k |

When a layer is over its share, the harness trims it the way the wiki index already works: titles and summaries stay, bodies go behind a tool. At 8k the plan says plainly that the project won't fit well and suggests a bigger window or a smaller tool set, instead of silently truncating. A **context meter** in the project's Settings shows this table for the chosen model.

### 6.2 The coordinator reads cards, not chats

The coordinator's prompt is small and fixed-shape:

- the goal and the brief,
- one **card** per open or recent thread: title, state, the brief's first line, the report (≤ 120 words), files touched,
- the last ~10 messages of the project chat (older ones summarized with `compact.rs`),
- tools: `start_thread`, `queue_thread`, `message_thread`, `stop_thread`, `wiki_read`, `wiki_search`, `library_search`, `remember`.

Even with 20 threads that's ~4k tokens. The coordinator never sees a thread transcript; if it needs detail it calls `message_thread` and the thread answers in a short report, the same contract as `delegate` (#32). This is how a 9B coordinator stays useful, and it's also exactly how this redesign's own coordinator works.

If the coordinator's model isn't up to tool calling (probe results from Lab tell us), the project chat falls back to **suggest mode**: it replies with proposed threads as cards you click to start. Routing never depends on a model being good.

### 6.3 Retrieval instead of pasting

Files, wiki pages and old threads are all retrieved, never pasted (except pins). `library_search` and `wiki_search` return snippets with a path, and the model reads more if it needs to. This is the same bet the wiki already made (#69), extended to the library. Bench task: "answer from a 40-page spec in the library" on qwen4 and a 9B model, before and after (§10).

### 6.4 One model at a time, so threads queue

A 35 GB model and a second 35 GB model don't fit in 48 GB. Ollama will swap them, and each swap costs 10–30 s plus RAM pressure. So:

- **Default: one working thread at a time.** Others wait as *queued*, in an order you can drag. The coordinator's model is small enough to stay loaded beside the thread model.
- **Parallel** is a project setting ("up to N threads at once"), offered only when the thread model's size × N plus the coordinator fits in RAM with headroom. We already read model sizes (`/api/tags`) and system RAM (#57, #65).
- A queued thread can be **promoted** ("Run now instead"); the working one finishes its current step and pauses.
- Sleep doesn't start while a thread is working, and a scheduled night waits for the queue to empty (or for "only when idle", as `sleepwhen.rs` already does).

### 6.5 Small reports, verified

Thread reports and live memory lines go through the same guards as Sleep: scrubbed for secrets, checked against the thread's own messages, dropped if unsupported. A 9B model's "I fixed it" without a passing check is reported as "says it fixed it; the check wasn't run". Goal threads keep "done is never the model's say-so".

## 7. Data model

Phase 0 took **v30** for the `usage` table and Phase 1 took **v31** for `projects.goal` and `projects.starters`. Threads are one migration, **v32**, plus settings JSON where we can:

- `projects`: `goal` and `starters` (v31, built); add `style TEXT` (JSON: checkIn, newThreads, updates, maxParallel), `coordinator_model TEXT`, `desk_id TEXT` (the project chat's conversation id).
- `conversations`: add `thread_state TEXT`, `thread_brief TEXT`, `thread_report TEXT`, `thread_kind TEXT`, `queue_pos INTEGER`. A project chat (desk) is a conversation with `thread_kind = 'desk'`. Old project chats get `thread_kind = 'chat'`, state from what `runState` shows today.
- `library_items`: `id, project_id, kind (file|artifact|image|diff|source), name, path, from_chat, created_at, pinned, summary`. Text lives on disk under `<data>/library/<project id>/`; chunks go in the existing code-index tables with a `library:` scope.
- `usage` (v30, built in Phase 0): one row per model step: `conversation_id, model, prompt_tokens, output_tokens, model_ms, wall_ms`. Subagent steps count toward the chat that started them.
- Brief = `pages/brief.md` in the wiki folder; no table.
- Project files (`projects.files` JSON) migrate to `library_items` on first open, pinned if the total fits today's budget, so nothing a project relied on disappears.

## 8. Architecture sketch

- `projects.rs`: goal, style, budgets; `prompt()` becomes `context_plan()` (§6.1).
- `desk.rs` (new): the coordinator. Builds its prompt from cards, owns the thread tools, runs on the coordinator model. Reuses the agent loop with a small tool set.
- `threads.rs` (new): thread state machine, queue, start/stop/promote, report capture at stop, worktree per code thread (`git.rs`), Goal runs as `kind = goal`.
- `library.rs` (new): add, extract (`attach.rs`), index (`index.rs`), search tool, pins.
- `wiki.rs`: always on for projects; `brief.md` helpers; live "Recent" lines.
- `night.rs`: consolidate "Recent" into the brief and pages.
- UI: `ProjectView.tsx` becomes the two-pane page; `ThreadList.tsx`, `ThreadCard.tsx`, `ProjectMemory.tsx` (grows out of `ProjectWiki.tsx`), `ProjectLibrary.tsx`, `ProjectSettings.tsx`, `ProjectUsage.tsx`.
- Headless: `project new --goal`, `project brief`, `thread start|list|report`, so bench can drive it.

## 9. Phased rollout

Each phase is one PR unless noted, has a preview route for screenshots, and leaves the app better even if we stop there.

**Phase 0: budgets and measurement.** ✅ Built. Replace fixed caps with the context plan (§6.1), record usage per model step, and add the context meter to the project page. Bench: today's prompt size per layer for Michael's real projects at 8k / 32k. Fixes the "files eat half the window" problem on its own.

**Phase 1: goal-first projects and the brief.** ✅ Built. Goal field and starter suggestions in the New Project dialog (§5.1); wiki on for every project; `brief.md` seeded from the goal and always in the prompt; Memory tab replaces the wiki card. Existing projects get an "Add a goal" line under the name; once a goal is set, **Suggest First Steps** plans from it. Built as: goal and starters on the project, `kickoff_project` (one JSON call, no tools), the brief in every project chat's prompt within its 5 % share (cap 1.5k tokens), a Brief card on the project page. The Wiki card stays as it is for now; it becomes part of a Memory view with Phase 2.

**Phase 2: threads.** ✅ Built. Thread fields (migration v32), states, the thread list on the project page, report capture at stop, live "Recent" memory lines, worktree per code thread with Merge / Open PR / Discard. Starter cards from Phase 1 start threads. No coordinator yet: you start threads yourself, and the queue runs them one at a time. As built: a thread is a project chat with `thread_state`, `thread_brief`, `thread_report` and, in a git folder, its own worktree and branch. The app sends the brief when a thread starts; when its run ends the report is its last reply, a thread with changes on its branch waits as *Ready for review* (Merge / Discard), and the model is asked once for up to three facts, which go under "Recent" in the brief. The next queued thread starts on its own only while you're on the project page or watching the thread that finished; otherwise it waits with **Run Now**. "Needs you" and Open PR are not built yet.

**Phase 3: the project chat (coordinator).** ✅ Built. `desk.rs`, cards-only prompt, thread tools, suggest-mode fallback for weak models, working-style dials, coordinator model setting. Bench: routing accuracy on scripted briefs with qwen4 and a 9B model. As built: off until you turn on **Project chat** in the new Working style card. Migration v33 adds `projects.style` (JSON dials) and `projects.coordinator_model`, and a `desk_messages` table, so the project chat never shows up as a chat. The coordinator gets the goal, the brief (twice a chat's share), up to 12 thread cards and the last 10 project chat messages, and answers in one JSON object with a reply and actions (`start`, `queue`, `stop`, `remember`) plus an optional wiki `search` (one lookup round). JSON instead of native tool calling, so any model works: a reply that isn't the JSON is shown as plain text with no actions, which is the suggest-mode fallback. The dials: *Start new threads* decides which actions run (Only when I ask = everything is a card with Start / Queue / Dismiss; When it helps = queues threads, never stops; Freely = may stop too), and new threads always join the queue so one model runs at a time. *Check in with me*: Rarely lets threads on their own branch write files without asking, Often starts new threads in plan mode. *Updates* sets reply length and which thread changes post a line in the project chat (no model call). Not built: routing bench, `message_thread`, and moving threads to a right-hand pane (they stay under the project chat).

**Phase 4: library and usage.** ✅ Built. Library tab, project files migrate to it, indexing and `library_search`, artifacts and images collected from threads, Usage tab. As built, with no migration: the Files card became **Library**. Each added file has a pin; pinned files are pasted into every chat as before (old files stay pinned), unpinned ones are only named in the prompt with their first line and are found with `library_search` (paragraph keyword search, top 8 passages) and read with `library_read` (6,000-character parts). Both tools are read-only and allowed, offered only when the library holds more than pinned files. **Made in this project** lists files chats wrote (`write_file`, `search_replace`) and images they saved, read back from their messages, with the chat that made each and Show in Finder; files that no longer exist (a discarded worktree) are left out. Wiki sources are searchable too. A **Usage** card shows model time per day for 14 days, the slowest chats and each model's share. Not built: embedding search (keyword search first; `index.rs` embeddings later if keyword search misses), copying library items into their own folder.

**Phase 5 (later, only if wanted): parallel threads and away steering.** "Up to N at once" when RAM allows; menu-bar summary of the project queue; notifications that let you answer a needs-you thread from the notification. Phone steering stays out until there's a sync story.

## 10. How we'll know it works

| Measure | How | Target |
|---|---|---|
| Room left for the chat | Phase 0 meter on real projects at 32k | ≥ 50% of the window before the first message (today: measured in Phase 0) |
| Starter usefulness | Michael's next 5 new projects | ≥ 1 starter started as-is in 4 of 5 |
| Memory carries over | Bench task: thread A learns a fact, thread B needs it | qwen4 uses it without being told, 9 of 10 |
| Coordinator routing | Scripted briefs: new work vs. follow-up vs. question | qwen4 ≥ 90%, 9B ≥ 75% or falls back to suggest mode |
| Library retrieval | Answer from a 40-page spec | Same accuracy as pasting, at a quarter of the prompt |
| No regressions | `npm run bench` (#67) | 8/8 on qwen4 stays 8/8 |

## 11. Risks

| Risk | Mitigation |
|---|---|
| The coordinator is one more slow model call per message | Small model, cards-only prompt, and plain questions about memory answered without starting anything |
| A weak coordinator routes badly or loops | Suggest mode; "Start new threads: only when I ask" default for 9B models |
| Live memory lines are wrong | Verify against the thread's messages; shown as "Recent" with source until Sleep or you accept them |
| Moving files to the library loses context a project relied on | Auto-pin what fits today's budget during migration |
| The project page gets busy | Threads pane collapses; a project with one chat looks like today |
| Two places to chat (desk and threads) confuse | The desk is labelled "Project chat"; threads open as normal chats; New Chat still works |

## 12. Open questions

1. **Threads for non-code projects.** Without a git folder, should a thread still get an isolated scratch copy, or just work in place?
2. ~~**Coordinator default.**~~ Decided 2026-12-15: opt-in per project until Phase 3 benches well on 9B models.
3. **Brief ownership.** May threads edit brief sections other than "Recent", or only Sleep and you?
4. **PRs.** Should "Open PR" use `gh` on your Mac, or stay with Merge / Discard only?
5. **Personal memory vs. project memory.** When you say "remember…" in a project chat, does it go to the project brief by default, or ask each time?
6. **Name.** "Project chat" and "threads" follow Claude's words. Keep them, or pick our own?
