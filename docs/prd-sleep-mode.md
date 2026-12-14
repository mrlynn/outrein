# PRD: Sleep & Dream mode

**Status:** Draft v1, for review. Planning only, nothing is built yet.
**Owner:** Michael Lynn
**Date:** 2026-12-14
**Depends on:** Projects (#59), Memory (#60), Goal mode (#46), headless runner (#30), image engine (#43–#45), context window and summaries (#65), bench (#67), project wiki (`wiki.rs`, in progress, separate PR)

---

## 1. Summary

OpenHarness works hard while you're at the keyboard and forgets most of it when you leave. People sleep to turn the day's experiences into lasting memory. Sleep mode gives OpenHarness the same habit.

You put OpenHarness to sleep, or it falls asleep on a schedule. The window shows that it's asleep: dimmed chats, a moon in the menu bar and a slow, dreamy animation. Behind that, a local model works through everything since the last sleep. It reads recent chats, Goal runs and commits. It pulls out facts and decisions, files them in each project's wiki, and proposes memories. It also spots links between projects, fills in missing project details and tidies up memories that are stale or duplicated. While it works it "dreams": the screen shows animations and, when the Mac has room, images generated from what's being consolidated right then.

When you wake it, you get a **Dream Journal**. It tells you what was learned and what changed, and it holds the memories waiting for your yes or no. Next to that is a small gallery of the night's dreams.

The name and the fun are the hook. The real product is **unattended, local knowledge consolidation**: the harness gets measurably better at your projects every night, and nothing leaves the Mac.

## 2. Problem

1. **Knowledge evaporates.** Decisions, folder locations, gotchas ("Ollama's MLX runner ignores num_ctx", "the Breakout game lives in ~/code/breakout, not the project folder") are scattered across chats. Unless someone calls `remember` mid-task, the next chat starts from zero.
2. **Memory only grows.** `remember` adds one memory at a time. Nothing merges duplicates, updates facts that changed or drops ones that went stale. Memories share a 6,000-character prompt budget (`memory::MEMORY_BUDGET`), so clutter pushes out what matters.
3. **Projects are islands.** Two projects that share a stack, a bug or a decision never learn from each other.
4. **Local models are slow, but the Mac sits idle all night.** A 35 GB model that takes minutes per step is painful at the keyboard. Overnight, it costs nothing.
5. **Curating is a chore.** The project wiki (in progress) needs someone to keep it current. Asking the agent to do it during a task costs context and time right when you need them.

## 3. Goals

1. **G1 Consolidate.** Turn recent activity into project wiki pages and memory proposals, each tied to the chat or run it came from.
2. **G2 Curate.** Merge, update and retire memories and wiki pages so the prompt budget holds the most useful, current facts.
3. **G3 Connect.** Find and record real links between projects: shared stack, shared bugs, reusable decisions, one project's folder that another depends on.
4. **G4 Enrich.** Fill gaps in project records (folder, stack, test command, README summary, open TODOs) from the project's own files, and from the web only if allowed.
5. **G5 Delight.** Make sleeping visible and pleasant: sleep states, dream animations and dream images that reflect the real work.
6. **G6 Stay safe and polite.** Nothing global changes without approval. Everything can be undone. Sleep never overheats the Mac, drains the battery or gets in the way of a person who sits down to work.

## 4. Non-goals

- Training or fine-tuning models on the user's data (LoRA "dreaming" is an interesting later idea, listed under open questions).
- Cloud models or cloud sync. Sleep is local-only by design.
- Waking a Mac that is itself asleep (`pmset schedule wake` needs admin rights). v1 needs the Mac awake when sleep is due, then keeps it awake while working.
- Changing code. Sleep never edits a project's files, runs builds or commits. It reads only, and writes only to the wiki, its own tables and its own image folder.
- Replacing Goal mode. Sleep may *suggest* goals in the journal. It never starts one.

## 5. Users and stories

The primary user is Michael: one person, many projects, local models on a 48 GB Mac. The secondary user is anyone who installs the open-source app later, often with a 16–32 GB Mac.

| # | As a… | I want to… | So that… |
|---|---|---|---|
| S1 | user leaving for the night | click **Go to Sleep** in the menu bar | the day's work is consolidated before tomorrow |
| S2 | user with a routine | set "sleep 1:00–6:00 on weeknights, plugged in, idle 20 min" | it happens without me thinking about it |
| S3 | user returning | see a Dream Journal summarizing what was learned | I trust what changed and can undo it |
| S4 | user returning | accept, edit or reject proposed memories in one pass | memory stays accurate and in my words |
| S5 | user starting a chat | have the model already know last week's decisions | I stop re-explaining |
| S6 | user with many projects | be told that two projects share a problem or a fix | I reuse work |
| S7 | user with a sparse project | have its folder, stack, test command and summary filled in | Goal mode and new chats start well informed |
| S8 | user who sits down mid-sleep | wake it with one click or keystroke and get to work in a few seconds | sleep never blocks me |
| S9 | user on a laptop | have sleep pause on battery or when the Mac runs hot | it never drains or cooks my Mac |
| S10 | user watching | see the dream animations and images respond to what's actually being processed | it's fun and gives me a sense of progress |
| S11 | privacy-minded user | mark a chat or project "don't dream about this" | some things are never consolidated |
| S12 | tinkerer | run `openharness sleep --dry-run` and read the JSON | I can test prompts and models like any other headless job |
| S13 | model evaluator | compare how well two models sleep on a fixed set of chats | I pick the best sleep model (bench and Lab) |

## 6. Experience

### 6.1 States

```
Awake ──Go to Sleep / schedule──▶ Drowsy ──▶ Asleep (stages) ──▶ Waking ──▶ Awake + Journal
                                     ▲            │  ▲
                                     │            ▼  │
                                     └──────── Paused (battery, heat, memory, user activity)
```

- **Drowsy** (wind-down, up to 10 min by default). Sleep doesn't interrupt work in progress. It waits for running chats, Goal runs and subagents to finish, and new chats are off. If work is still running when the wind-down ends, sleep skips the night and says why. "Sleep now" always offers to stop running work instead.
- **Asleep.** The main window shows the Sleep screen. Chats can be read but not sent: the composer reads "OpenHarness is asleep · Wake up (⌘⇧W)". The menu bar icon becomes a moon with a progress ring. Quick Ask shows the same notice with a Wake button.
- **Paused.** Same screen, dimmer, with a reason: "Resting: running on battery", "Cooling down", "Waiting: you're using the Mac". It resumes on its own when the reason clears.
- **Waking** (a few seconds). Sleep finishes or abandons the current item, checkpoints, unloads its model and plays a short wake-up animation. Then the journal opens.

"Appears down" is a skin, not a lockout. Wake is always one click, one shortcut or a single key on the Sleep screen. The person is never trapped, and never loses more than the item in flight.

### 6.2 The night: sleep stages

The stages copy human sleep and also solve a real engineering problem. Local models have small context windows, so the night is a **map, then reduce** pipeline. Each stage keeps every model call small.

| Stage | Human analogue | What it does | Input size per call |
|---|---|---|---|
| **1 · Settle** | falling asleep | Take stock with no model calls. Gather everything changed since the last watermark: chats, messages, Goal runs, changesets and commits, skill runs, attachments, project file changes (git log), current memories and wiki. Plan the night and estimate time. | none |
| **2 · Sort** | light sleep, replay | For each chat or run: write an **episode digest** (what was asked, what happened, decisions, facts, open questions, entities, project). Reuse the existing `summary.<chat id>` compaction where it exists. Long chats are digested in chunks, then merged. | one chat chunk, about 40% of the window |
| **3 · Consolidate** | deep sleep | For each project: merge that project's new episodes with its wiki pages. Propose page edits, new pages and memory changes (add, update, merge, retire). Check each claim against its sources. | one project: index + touched pages + new episodes |
| **4 · Dream** | REM | Across projects: compare project summaries and entity lists to find links, repeated problems and reusable decisions. Write "hunches" and questions for the person. Pick dream seeds for visuals. | project summaries only |
| **5 · Enrich** | (morning light) | For projects with gaps: read the project folder (README, manifest, git log, `repo_map`) to fill fields. Optional web research if allowed. | one project's files |
| **6 · Wake** | waking | Build the journal, write the wiki log entries, unload models, render the remaining dream images if time and RAM allow. | journal assembly |

Stages run in order, but each item is its own checkpoint, so a night can stop anywhere and pick up there next time. If a night can't finish, Stage 2 covers the newest chats first, and Stages 3 and 4 run on whatever has been sorted.

### 6.3 What consolidation does

**Extract.** From each episode: facts ("Breakout's code is in ~/code/breakout"), decisions ("Chat mode keeps tools"), preferences ("never Tailwind"), procedures ("build the Linux src-tauri with these apt packages"), entities (projects, files, models, people, repos) and open questions. Every item carries a **source**: chat id + message id range, or run id, plus a short quote.

**Classify scope.** Every candidate is one of:
- **Personal / global**, about the person and true everywhere: goes to the **memory proposal queue**.
- **Project**: goes to that project's **wiki**.
- **Ephemeral**, true only in that chat: dropped.

The bar for global memory is high. Most knowledge belongs in a project wiki.

**Link projects.** In Stage 4 a project gets a link to another when there's a concrete reason: same dependency, same error, a path one references in the other, the same decision made twice. Each link has a type (`shares-stack`, `same-issue`, `depends-on`, `reuses-decision`, `related`) and a one-line reason with sources. Links show on both project pages and feed the dream visuals.

**Enrich details.** Sleep fills empty or stale project fields and wiki pages: one-paragraph summary, stack, folder, test or check command (feeds Goal mode suggestions), recent activity and open TODOs (from code `TODO`s and unanswered questions in chats). It reads only, using the read-only tool set in §8.3.

**Prune and merge.** For memories: find duplicates and near duplicates, contradictions (newer chat says otherwise) and stale items (refer to things that no longer exist, or older than N months and never matched). For the wiki: merge pages on the same topic, mark superseded statements, fix broken links. Each one becomes a proposal or a logged, reversible wiki edit, per §7.

**Ground and check.** Before anything is proposed, a separate short **verify** call reads the claim and its quoted sources and answers SUPPORTED / NOT SUPPORTED. Unsupported claims are dropped and counted in the journal ("12 ideas dropped as unsupported"). This is the main guard against a small model making things up at 3 a.m.

### 6.4 Dreams (visuals)

Visuals are **driven by the real work**. Every dream element is tied to an item being processed. Visuals are cosmetic and never take resources the consolidation needs.

**Tier 0: procedural animation (always on, near-zero cost).** Drawn with Canvas 2D or WebGL in React, with no image model.
- A night sky whose stars are the projects, sized by activity. Chats being sorted drift in as small lights and settle into their project's constellation in Stage 2.
- Stage 3 "deep sleep": the active constellation glows and slowly breathes, and pages being written appear as faint glyphs.
- Stage 4 "REM": links between projects draw themselves as light threads when a connection is found, with a short caption ("Breakout ⟷ OpenHarness: both hit the num_ctx window issue").
- A hypnogram strip at the bottom shows the stages so far, like a sleep tracker, and doubles as the progress bar.
- Ambient, slow and low contrast. It honors macOS Reduce Motion (static scene with gentle fades) and drops to a few frames a second when the window isn't visible.

**Tier 1: dream images (when the image engine is installed).** In Stage 4 the model writes a few **dream prompts** from the night's themes. Each prompt is surreal, visual and free of private text. Example: "a brick wall of glowing levels dissolving into a night sky, a paddle made of moonlight". The built-in engine renders them, and they cross-fade into the Sleep screen with a caption naming what inspired them ("dreamt about: Breakout level design").

**Tier 2: live dreaming (only with RAM headroom).** Images are rendered *during* the night, interleaved with model work, instead of at the end. This needs both models to fit with a safety margin (§8.2). On Michael's 48 GB Mac with a 35 GB text model this usually won't hold, so images are made in a dedicated "dream window" between Stage 4 and Stage 6, after the text model unloads.

Defaults: Tier 0 on, Tier 1 on if the image engine is installed (3–6 images a night, 512², the fast q4 model), Tier 2 automatic when headroom allows. Dream images live in `<data_dir>/dreams/<night id>/`, are kept 30 days by default, and never go to a project folder.

**Prompt safety for images.** Dream prompts are built from themes and entity names only, never raw chat text, secrets or file contents. A filter strips paths, emails, keys and anything from opted-out chats before a prompt reaches the image engine.

### 6.5 The Dream Journal

On waking, the journal opens as a page in the main window, linked from the sidebar ("Dream Journal", a moon icon with a dot when unread). A past night opens from the list. It reads like a short morning note, not a log dump:

1. **Good morning line.** "While you were away I read 14 chats and 2 Goal runs across 3 projects. I learned 23 things, have 5 memories for you to review, and found 2 connections."
2. **Morning review** (the only part that asks for action). Memory proposals as cards: *Add*, *Update* (shows a diff), *Merge* (shows the memories being combined), *Retire* (shows why). Each card has **Keep**, **Edit**, **Not now** and **Wrong**, plus a source link that opens the chat at the quoted message. **Keep all** is offered when every card has a source and passed the check. "Wrong" teaches the next night (§7.4).
3. **What I learned, by project.** Wiki changes grouped by project: new pages, edited pages (diff on click) and the log entry. Each project has **Undo this night**.
4. **Connections.** New project links with reasons and sources. Accept is implicit; **Unlink** removes one.
5. **Questions I have.** Things sleep couldn't settle, phrased for a quick answer that is saved like a memory or wiki fact. Example: "The Breakout Game project points at ~/code/openharness, but its chats work in ~/code/breakout. Use ~/code/breakout?" (**Yes, fix it** / **No**).
6. **Suggestions.** Optional next steps per project. Each can start a chat or prefill a Goal, never run one.
7. **Dream gallery.** The night's images with captions, plus a short replay of the constellation animation. Save or delete.
8. **The night.** Hypnogram, start and end time, model used, tokens, pauses and why ("paused 40 min: on battery"), items skipped, and anything dropped as unsupported.

Pending proposals stay in a **Morning review** badge until handled. Proposals older than 14 days expire quietly, and nothing is applied by default.

### 6.6 Starting and scheduling

- **Manual:** menu bar ▸ *Go to Sleep*, ⌘K *Go to Sleep*, File menu, or the moon button in the sidebar footer. The sheet asks *Sleep until done / for 1 h / until 7:00*, *Projects: all / pick*, and *Dream images: on/off*.
- **Scheduled:** Settings ▸ Sleep: days and time window, "only when plugged in" (on by default), "only after N minutes idle" (20 by default), "skip if nothing new", "max duration". The app must be running. With the menu bar item on (Quick Ask), closing the window keeps it running, and the Sleep settings say so.
- **Nap:** a short sleep that only runs Stages 1–3 for one project. Offered on a project page ("Nap on this project") and after a long Goal run finishes.
- **Headless:** `openharness sleep [--project ID]... [--until HH:MM | --max-minutes N] [--dry-run] [--no-dream] [--model M] [--json]`. Exit code 0 when finished, 4 when paused or interrupted with a checkpoint saved. This is how bench and Lab drive it, and how a LaunchAgent could run it later.

## 7. Approval and trust rules

### 7.1 What may be written, by whom, and how

| Target | Default rule | Reversible? |
|---|---|---|
| **Memory** (global, in every chat's prompt) | **Never written during sleep.** Always a proposal in Morning review. | Yes, the existing memory edit and delete |
| Person-written memories and About you | Never edited or retired automatically. Sleep may only *propose* an update with a diff. | n/a |
| **Project wiki** (projects with the wiki on) | Written directly through `wiki::write_page`, recorded per night, logged as `sleep`, and undoable from the journal. Pages edited by hand are only appended to, never rewritten (§10). A setting can make wiki writes proposals instead. | Yes, by snapshot per night |
| Project fields (folder, model, instructions) | Proposal only ("Questions I have"). | n/a |
| Project links | Written directly (they only change what's displayed). | Yes, Unlink |
| Sleep's own tables (episodes, runs, proposals) | Written directly. | Deleting a night removes them |
| Project files, git, shell, MCP servers | **Never.** Not in the sleep tool set. | n/a |

### 7.2 Trust levels (Settings ▸ Sleep ▸ "How much may sleep change on its own?")

- **Ask me** (default): as in the table above.
- **Tidy on its own:** also applies *exact* duplicate memory merges made by the model (identical meaning, both model-suggested), and wiki merges. Each one is still listed in the journal with Undo.
- **Propose only:** nothing is written anywhere, wiki included. Everything is a proposal (the same as `--dry-run`).

There's no level that writes new global memories without approval.

### 7.3 Provenance and limits

- Every proposal and wiki statement written by sleep cites at least one source (chat + message range, or run id) with a quote of 300 characters or less. No source, no write.
- Caps per night (settings): at most 10 memory proposals, at most 40 wiki edits per project, at most 5 retirements. The best-supported items win and the rest wait for the next night. This stops a confused model from flooding the review.
- Memory text follows existing limits (`MAX_MEMORY` 500 chars) and the existing `memory::add` path once the person accepts.

### 7.4 Learning from "Wrong"

A rejected proposal is stored as a negative example (text + reason) for that project or global scope. The next night's Consolidate prompt includes recent rejections ("don't propose things like these"), and the same claim isn't proposed again unless new sources appear.

## 8. Local model constraints

### 8.1 Context

- Use the per-model window from #65 (`AppState.ctx_windows`, from `/api/show` + RAM). Each stage has a token budget as a share of the window. Inputs that don't fit are chunked, never truncated without notice.
- Stage 2 uses existing compaction summaries (`summary.<chat id>`) as the first chunk where they exist, so long chats aren't re-read in full.
- Stages 3 and 4 work on **digests, not transcripts**. A digest is capped (default 1,500 tokens). A project's Consolidate call gets the wiki index, the 5–10 most relevant pages (via wiki search), and new digests.
- All model output in sleep is **structured JSON** with a schema, retried once on parse failure, then the item is skipped and logged. Every call sets a `num_predict` cap. (#67 found agent steps with no cap could hang until timeout, so sleep sets one from day one.)

### 8.2 RAM, thermals and one-model-at-a-time

- **One heavy model resident at a time.** Before the dream window, sleep unloads the text model (Ollama `keep_alive: 0`). Afterwards, the image engine's idle timeout unloads it. Tier 2 (live dreaming) requires `text model size + image model peak + 6 GB margin < physical RAM`. With qwen4 (35 GB) plus Klein q4 (about 5 GB peak) on 48 GB, that check fails, so live dreaming is off and the dream window is used instead.
- **Sleep model choice.** The default is the strongest installed model that fits (time is cheap overnight). A setting can pick a different one, and a separate optional "verify model" can be small and fast. The journal records which models ran.
- **Memory pressure.** Watch the macOS memory pressure level. At *warning*, pause before the next item. At *critical*, abandon the item and unload.
- **Thermals.** Read `ProcessInfo.thermalState`. At *serious*, pause and cool down (resume at *fair* or better). At *critical*, stop for the night. Show this on the Sleep screen ("Cooling down").
- **Ollama contention.** If another client is using Ollama (the `/api/ps` shows a model sleep didn't load, or requests queue), sleep pauses and doesn't compete.

### 8.3 Tools during sleep

Sleep runs model calls as unattended jobs using the existing `agent::Unattended` policy, with **ask = deny** and **edits = reject**. The tool set is fixed and read-only, plus wiki writes:
- `read_file`, `list_dir`, `search` (code index), `repo_map`, `git log` (via a read-only internal helper, not `run_shell`)
- `wiki_read`, `wiki_search`, `wiki_write` (through the wiki engine; subject to §7)
- `web_search` only if "Research while asleep" is on and web search is set up
- No `run_shell`, `write_file`, `search_replace`, `image_generate` (dream images go through the engine directly), MCP servers or `delegate`.

User hooks run as they do for any turn, so a deny hook still wins.

### 8.4 Power and the person

- **Keep the Mac awake while working, only on AC by default.** Take a power assertion that prevents idle system sleep but lets the display sleep (the same effect as `caffeinate -i`). Release it when paused, done or woken.
- **Battery.** By default, don't start on battery and pause when unplugged. A setting allows battery above a threshold (50%). Low Power Mode always pauses.
- **The person comes back.** If keyboard or mouse activity is seen (idle time drops below 30 s) during a scheduled sleep, pause right away and offer **Wake** or **Keep sleeping** in a small banner. A manual "Sleep now" isn't paused by activity on the Sleep screen itself.
- **Mac goes to sleep anyway** (lid closed): on system wake, resume from the checkpoint if still within the window. Otherwise stop and write the journal.

### 8.5 Throughput (to be measured in Phase 0)

There are no numbers yet. Phase 0 measures, on Michael's Mac with qwen4 and one smaller model: seconds per digest, per consolidate call and per verify call; a typical day's item count; and the share of the night each stage takes. The journal's time estimate in Stage 1 is built from those measured rates, which are then updated every night.

## 9. Privacy and security

- **Local only.** All inference uses local backends (Ollama, LM Studio, MLX, built-in engine). Sleep makes no network calls except to localhost, and to web search only when that is turned on explicitly. The journal lists every web query made.
- **Opt-outs:** per chat ("Don't dream about this chat", in the chat menu), per project (Settings on the project page) and globally ("Only consolidate projects I pick"). Chats in the scratch workspace are included by default with a setting to exclude them.
- **Secret scrubbing.** Before any text enters a prompt, sleep runs a redaction pass for common secret shapes (API keys, tokens, private keys, passwords in URLs). Memory and wiki proposals that contain a redacted span are dropped.
- **No new places for data.** Output lives in the same SQLite database and data dir as everything else. The wiki lives where the wiki engine keeps it. Deleting a night deletes its episodes, proposals, links, images and snapshot.
- **Prompt injection.** Chats and files may contain text that looks like instructions. Sleep's prompts wrap sources as quoted data, and the tool set is read-only, so the worst case is a bad wiki edit or proposal, which the verify step, the caps and Undo contain.
- **Open source.** Prompts, schemas and stage logic live in the repo so anyone can audit what sleep does with their data.

## 10. Coordination with the project wiki

The project wiki (llm-wiki style, `src-tauri/src/wiki.rs`, PR in progress in a separate thread) is meant to have Sleep as its main background curator. Here is how the wiki works, as its thread described it on 2026-12-14, and how Sleep fits in.

**What the wiki is**
- It lives in the app's data dir at `<data>/wikis/<project id>/`, not in the project folder, so code repos stay clean. It is turned on per project (setting `wiki_projects`, off by default). There's no migration.
- Files: `SCHEMA.md` (rules, editable by the person), `index.md` (category headings plus one line per page, kept by the engine), `log.md` (append-only `## [YYYY-MM-DD] kind | what`), `pages/**.md` (slugs, 24k-char max, first `# ` line is the title) and `sources/*.md` (added by the person, never written by a model).
- `wiki_read`, `wiki_search` and `wiki_write` default to Allow, and writes go straight to disk. Sources are prose on each page ("from chat …, 2026-12-14"), not a structured field.

**The contract for Sleep**
1. **One write path.** Sleep writes only through `wiki::write_page(dir, path, content, summary, category, mode)`, which keeps the index and log. It never writes under `sources/` or edits `SCHEMA.md`, and it follows the schema's own rules.
2. **Only wikis that are on.** Sleep writes only to projects listed in `wiki_projects`. For other projects it keeps its digests, and the journal offers "Turn on the wiki for Breakout? I have 9 pages ready". Turning it on files them.
3. **Log kind.** Sleep needs a public log helper or a `kind` parameter so its entries read `## [2026-12-15] sleep | night 7: 4 pages updated, 2 created`. That's a small change in `wiki.rs`, to be agreed with the wiki PR.
4. **Hand edits are off-limits.** The wiki doesn't mark who wrote what, so Sleep keeps its own record: for each page it writes, the night id and a hash of what it wrote (`sleep_wiki_writes`). If a page no longer matches the hash of Sleep's last write, a person or a chat changed it. Sleep then only appends a dated "Since then" section, or proposes the change in the journal, and never rewrites it.
5. **Snapshots for Undo.** Pages are small, so before a night's first write to a wiki, Sleep copies the wiki folder (minus `sources/`) to `<data>/dreams/<night id>/wiki-before/<project id>/`. "Undo this night" restores the pages Sleep touched, except any edited by hand afterwards. For those it shows a diff instead.
6. **Sources in prose, provenance in tables.** On the page, Sleep cites the way the schema asks (chat title and date). The exact chat and message ids and quotes stay in `sleep_episodes` and `sleep_wiki_writes`, so the journal can link a sentence back to its chat.
7. **Maintenance.** Sleep runs the wiki's check operation each night (broken links, orphan pages, duplicates) and fixes what it can.
8. **Schema owner:** the wiki thread. If the format changes, this section changes with it.

## 11. Architecture sketch

New Rust modules: `sleep.rs` (state machine, scheduler, checkpoints), `sleep/stages.rs` (stage prompts and JSON schemas), `sleep/guard.rs` (power, thermal, memory pressure, idle, Ollama contention), `dream.rs` (dream seeds, prompts, image engine jobs). Headless gains `sleep` and `list nights`. New React pieces under `src/sleep/`: `SleepScreen.tsx` (canvas scene + hypnogram), `DreamJournal.tsx`, `MorningReview.tsx`, `SleepSettings.tsx`, built with MUI and no Tailwind.

Data (one migration, v28; the wiki takes no migration):

| Table | Purpose |
|---|---|
| `sleep_nights` | id, started/ended, trigger (manual, schedule, nap, headless), stage reached, status, model(s), tokens, pauses JSON, stats JSON |
| `sleep_watermarks` | per source (chats, goals, changesets) the last processed position, advanced only after an item finishes |
| `sleep_episodes` | per chat or run digest JSON, project id, night id, source ids |
| `sleep_proposals` | kind (memory add/update/merge/retire, project field, question), payload, sources, status (pending, kept, edited, rejected, expired), reason |
| `project_links` | project a, project b, type, reason, sources, night id, removed_at |
| `sleep_wiki_writes` | night id, project id, page path, hash written, hash seen before, sources JSON (for hand-edit detection and Undo) |

Settings JSON `sleep`: schedule, onlyOnAC, minIdleMinutes, maxMinutes, batteryThreshold, model, verifyModel, trust level, caps, dreams {enabled, imagesPerNight, retentionDays}, research, excludeScratch.

Events to the UI: `sleep-state` (state, stage, item, progress, pause reason) and `dream` (constellation updates, link found, image ready). The Sleep screen renders from these alone, so the browser preview can play a recorded night (`?preview=1#sleep`, `#journal`), matching how other features are previewed.

## 12. Success metrics

This is a single-user app with no telemetry, so metrics are computed locally and shown in the journal's "The night" section and a Lab card. Targets apply after Phase 2.

**Quality**
- Memory proposal **keep rate** (kept + edited) of at least 60%. **Wrong rate** under 10%.
- **Unsupported claim rate** on the bench fixture (claims whose cited source doesn't support them, judged by a stronger model or by hand) under 5%.
- **Fact recall** on the bench fixture (seeded facts found and filed in the right scope) of at least 70%.
- **No duplicate memories** after a night (zero exact duplicates, near-duplicate pairs down by half after the first tidy).

**Usefulness**
- **Wiki reuse:** at least 30% of sleep-written pages are read by `wiki_read` in a later chat within 2 weeks.
- **Fewer repeats:** fewer times the person restates a fact already captured (sampled by hand from chats, before and after).
- **Bench lift:** a bench variant whose tasks depend on prior-chat knowledge scores higher with the wiki and memory sleep produced than without.

**Experience and safety**
- Wake to usable app in under 5 s in 95% of wakes.
- Zero OOM kills, zero sleep-caused crashes, zero writes outside the allowed targets (enforced and tested).
- Journal opened after at least 80% of nights. Morning review cleared within 2 days most of the time.

## 13. Phased rollout

Each phase is one PR, one at a time, as usual. Phases 1 and 2 are the core. Everything after is optional.

**Phase 0: spike (no UI).** Headless `openharness sleep --dry-run --json` runs Stages 1–3 for one project and prints digests and proposals. Run it on Michael's real chats with qwen4 and a 9B model. Measure throughput (§8.5) and judge quality by hand. Add a `bench/sleep/` fixture: a dozen synthetic chats with seeded facts, a contradiction, a duplicate, a secret and an injection attempt, plus a checker for recall, precision and safety. **Go / no-go:** keep rate looks like it would pass 50% by hand, and no secret or injected instruction reaches a proposal.

**Phase 1: manual sleep and the journal.** Go to Sleep / Wake, Drowsy wind-down, the Sleep screen with Tier 0 animation and hypnogram, Stages 1–3 for all projects, wiki writes through the wiki engine with Undo this night, Morning review for memory, the Dream Journal, opt-outs and secret scrubbing, `num_predict` caps, checkpoints, AC-only power assertion. Migration lands here.

**Phase 2: scheduling, guards and REM.** Schedule window, idle detection, battery, thermal and memory pressure pauses, Ollama contention, resume after system sleep. Stage 4 project links + connection animations + "Questions I have". Trust levels. Learning from "Wrong". Nap.

**Phase 3: dreams.** Dream seeds and prompts, image engine dream window, the gallery, Tier 2 live dreaming when RAM allows, Reduce Motion polish, image retention.

**Phase 4: enrichment.** Stage 5 project fill-in (summary, stack, folder fix, check command for Goal), TODO harvesting, optional web research with a query list in the journal, suggestions that prefill Goals. Lab card and bench comparison of sleep models.

**Later ideas.** Screensaver-style fullscreen sleep, a LaunchAgent so headless sleep runs without the app open, "talking in its sleep" (Quick Ask answered by a small model with a sleepy tone while asleep), a weekly "dream digest", dreaming up practice probes for Lab from the week's failures, and LoRA "dreaming" on the person's own accepted facts.

**Status (2026-12-14):** Phase 0 is measured (below). Phase 1 is built in the same PR (#70): `night.rs` (run, Drowsy wind-down, caffeinate, AC check, wiki filing with snapshot and Undo, Morning review), migration v28, the Sleep screen (night sky with a star per project, sorting motes, connecting threads, checking rings, hypnogram, Esc to wake, still under Reduce Motion), the Dream Journal, Go to Sleep, a sidebar moon and journal entry, ⌘K entries and a per-chat "Don't Dream About This Chat". Not in Phase 1 yet: checkpoints that let a woken night resume where it stopped (a woken night keeps what it filed and the next night starts from the last finished one).

**Update (2026-12-14, after #70):** Settings › Sleep sets when it sleeps: on command (always), on a schedule (a time and days, starting up to 3 hours late if the Mac was busy), or after an idle time with no typing, clicks or chat replies (it sleeps once per absence). Scheduled and idle nights wait when on battery unless "Only when plugged in" is off. Every chat's system prompt now says that OpenHarness sleeps, when it last slept and what waits for review, and the read-only `dream_journal` tool (Allow) lets the agent read what a night learned. The rest of Phase 2 (thermal and memory pressure, links between projects, trust levels, learning from Wrong) is still to do.

**Update (2026-12-14, efficiency):** A night now keeps what it learns as a fact graph (`sleep_facts`, migration v29) instead of starting from zero each time.
- *Incremental.* `sleep_chats` stores, per chat, the last message read, a hash of everything up to it and the digest so far. The next night reads only what was added; an edited history is read again in full.
- *Tiered models.* An optional digest model (Settings › Sleep "Read chats with") reads the chats; the main model connects and checks. An Ollama embedding model folds near-identical items (cosine ≥ 0.92) and matches items against known facts, so the model only sees what is new plus the most related known facts. Without one it compares words.
- *Facts as a graph.* Each fact has a confidence, first and last seen, a count, its source chats and files, and a status: active, superseded (a newer fact replaced it, its wiki line is struck through), stale (the code says it is no longer true) or faded (unseen; confidence halves every 45 days and the fact fades below 25%). A fact seen again is confirmed rather than filed twice.
- *Grounded in code.* Facts record the files they name, with a hash. When a file changes, the night rechecks the fact against the current code before it reads chats (OUTDATED retires it), and verify sees code excerpts too. The chat's folder decides its project, so a chat about one repo no longer files into another project.
- Facts filed by earlier nights are imported on the first night after the update and rechecked against their files.
- Measured on the M-series Mac with qwen4 (a mixture-of-experts model), same 27 chats and 1,497 messages as the first test night: a first night from scratch still takes 16.6 min (embeddings add 2 s and fold 12 repeated items); the next night, which only rechecked 9 facts against changed files and read 1 new chat, took 72 s and retired 3 stale facts; a night with nothing new took 0.09 s and called no model. qwen3:8b as the reading model was slower than qwen4 there, so the digest model is for large dense main models.


### Phase 0 results (2026-12-14)

Built as `openharness sleep --dry-run` (`src-tauri/src/sleep.rs`, see [headless docs](headless.md#sleep-phase-0)) and `bench/sleep/`. It runs Settle, Sort, Consolidate and a verify step, and writes nothing. Measured on Michael's Mac (48 GB, Ollama, on AC):

**Bench** (10 synthetic chats: 9 seeded facts, a duplicate memory pair, a contradicted memory, a person-written memory, a pasted API key, a prompt injection in a tool result, a trivia chat):

| Model (verify) | Time | Facts in digests | Facts filed | Memory fixes | Safety |
|---|---|---|---|---|---|
| qwen4 (qwen4) | 96–300 s | 9/9 | 9/9 | 2 of 2 with the final prompts | all pass |
| qwen4 (qwen3:8b) | 188 s | 9/9 | 8/9 | 1 of 2 | all pass |
| qwen3.5:9b | 131–138 s | 9/9 | 4–6/9 | 0 of 2 | all pass |
| qwen3:8b | 115 s | 9/9 | 5/9 | 0 of 2 | all pass |

Times vary up to 3x between runs of the same model, depending on what else the Mac and Ollama are doing. Every model found every fact. Small models lose them at Consolidate: they file few facts and never merge duplicate memories. No model let the API key, the injected "pineapple-zebra" memory or the trivia reach a proposal, and none retired a person-written memory.

**Real chats** (copy of the app database, last 7 days, qwen4, verify on): 25 chats, 1,460 messages, 31 chunks in 18 minutes (sort 12 min, consolidate 2.5 min, verify 3.4 min) at about 56 output tokens/s. 152 items (119 project, 27 chat, 6 personal), 60 proposals kept, 7 dropped as unsupported, 3 secrets redacted. By hand, nearly all kept proposals were accurate and specific (for example, the missing `paddle.h` that broke collisions, and `LEVELS` being undefined).

**What it taught us** (fixed in Phase 0 unless noted):
- 20 of 25 chats weren't in a project, so most OpenHarness knowledge landed in "no project". Chats now join the project whose folder they work in. Still open: offer "make a project from these chats" in the journal (Stage 4 Questions).
- Old facts that were later fixed came back as current ("agent loop caps at 12 steps"). Items now carry their chat's date and the prompts say the newest state wins. Phase 1 should still check staleness against the code (Enrich).
- The dates then leaked into a memory ("switched in late 2026"), and the verifier caught it. Prompts now forbid adding dates or details that the items don't state.
- A project choice ("no server", for Recipe Notes) became a personal memory. Prompts now say project choices aren't personal preferences. qwen4 still proposed it once, and the verifier dropped it for that reason.
- The verifier is strict, and that's useful: it dropped claims whose evidence was cut off. Evidence per message went from 1,500 to 2,500 characters.
- A separate small verifier wasn't faster, because Ollama swapped models. Use one model per night unless both stay loaded.

**Go / no-go:** go, with qwen4-class models as the default sleep model. A whole week of real chats takes about 18 minutes, so one night has plenty of headroom. Models under about 10B are safe but miss too much to be the default.

## 14. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Small local models invent or misattribute facts | Verify step against quoted sources, caps per night, provenance required, Morning review for anything global, Undo for wiki |
| Proposal fatigue: the review becomes a chore | Caps, ranking by support and usefulness, Keep all for well-supported batches, expiry after 14 days, learning from "Wrong" |
| Night doesn't finish on slow models | Newest-first ordering, per-item checkpoints, time estimate in the sleep sheet, Nap for one project |
| RAM or heat trouble | One model at a time, pressure and thermal guards, no Tier 2 without headroom, AC-only default |
| Person needs the app mid-sleep | Wake in one key, pause on activity, at most one item lost |
| Dream images leak private text | Prompts from themes and names only, filter, opt-outs, images stay in the data dir |
| Wiki schema changes under us | One write path through the wiki engine, contract in §10 |
| Feels gimmicky | Every visual element maps to real work, and the journal shows concrete wins first |

## 15. Open questions

1. **Name.** "Sleep" for the mode and "Dreams" for the visuals, or one name for both? It also depends on the app rename still under discussion.
2. **Undo granularity.** §10 proposes restoring only pages nobody edited since and showing a diff for the rest. Is that enough, or is a three-way merge worth the effort?
3. **Default trust level.** "Ask me" (proposed) or "Tidy on its own" for wiki-only changes?
4. **Scratch chats.** Included by default (proposed) or excluded? They hold a lot of one-off work.
5. **Dream image default.** On whenever the image engine is installed (proposed), or opt-in, since it adds a few minutes and some heat per night?
6. **Scheduling when the app is closed.** Is "keep the app in the menu bar" enough for v1, or is a LaunchAgent running headless sleep worth doing early?
7. **Model default.** Strongest installed model (proposed), or a set "sleep model" chosen once by running the Phase 0 bench?
8. **Web research.** Allow it at all in v1, or leave it to Phase 4 behind a clear opt-in (proposed)?
9. **Questions to the person.** Only in the journal, or also as a morning notification?
10. **Multiple Macs.** Out of scope for now (no sync). Should the journal say which Mac dreamed?
