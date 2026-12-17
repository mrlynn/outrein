# Outrein Bots: an always-on assistant for knowledge workers, on local models

Design and research note, 17 December 2026. No code was changed.

## 1. The short answer

Yes, it can be built with free, open-weight models running on a Mac, and Outrein already has most of the parts. What it can't match is the "always on, in the cloud, while your laptop is shut" part of Claude Duet, and a 35B local model is a noticeably weaker writer and planner than Opus-class models. The design below leans into what local does well (private, inspectable, free per run, works over your own files) and routes around what it does badly (long tool chains, judgment calls, sending things on your behalf).

The core idea: **a bot is a saved profile plus a trigger plus an inbox.** It wakes on a schedule or an event, gathers new material with plain code, lets the model triage and draft, and leaves anything that would leave the machine as a proposal you approve. Most runs end with "nothing needs you."

Rough size: a useful first version (scheduled bots over local sources, a proposals inbox, three templates) is about 4 to 6 weeks of focused work on top of what exists. Connectors to mail and calendar accounts, event triggers and a background agent take it to roughly 3 months. Those are guesses from reading the code, not estimates from a plan.

## 2. What the "bots" products actually do

As of late 2026 the category is Claude Duet (Anthropic, October), OpenAI Dots and Meta Muse (September), and Grok Bot (beta since August). Duet is the best documented:

- It runs on Anthropic's own cloud VM with a browser, so work continues when your devices are off. It checks connected accounts every few hours rather than reacting to events instantly.
- It sends a short morning summary, then messages you only when something needs attention.
- It reaches apps through connectors (Gmail, Slack, Stripe, Docusign and thousands more) or its cloud browser. It can't read local Mac files.
- One ongoing thread, plus Tasks for ongoing work, Make for bigger deliverables, and topic channels. Memory and skills come from your Claude account.
- It asks before sending messages, paying, signing or deleting, and some actions (trading, moving money) are off-limits even with approval. Only the user can mark a task done.

Sources: [The Decoder](https://the-decoder.com/anthropic-takes-on-grok-bot-metas-muse-and-openais-dots-with-its-always-on-agent-claude-duet/), [Flavio Copes' deep dive](https://flaviocopes.com/claude-duet.md), [TechCrunch](https://techcrunch.com/2026/10/22/claude-duet-app-is-anthropics-bet-on-agents/), [AlternativeTo](https://alternativeto.net/news/2026/10/anthropic-launches-claude-duet-to-compete-with-openai-dots-meta-muse-and-grok-bot/). I couldn't find solid feature detail on Dots, Muse or Grok Bot beyond "always-on personal agent."

So the pattern to copy is: poll on a schedule, triage, brief, interrupt rarely, draft rather than send, approve anything outward-facing.

## 3. What Outrein already has

Reading `src-tauri/src`, Outrein is much closer than "chat app plus tools." Mapped to what a bot needs:

| A bot needs | Outrein today |
|---|---|
| An agent loop that can run with nobody watching | `agent::run_unattended` with an `Unattended { ask, edits }` policy, used by bake-off, headless and Sleep. `steplimit.rs` stops loops that repeat. |
| Instructions, model and a tool allow-list per bot | Agent profiles (`profiles.rs`), fast/heavy routing (`router.rs`), skills and slash commands, plugins and marketplaces in Claude Code's layout. |
| Tools and connectors | MCP over stdio and Streamable HTTP (`mcp.rs`), `fetch_url`, `web_search` (SearXNG or Brave), file tools, Seatbelt-wrapped `run_shell`, computer use over the accessibility tree. |
| Scheduling and background work | Sleep mode: `sleepwhen.rs` (set time or idle), `night.rs` (a real overnight pipeline), `sleep.rs` (Settle, Sort, Consolidate, Verify) with a 3-hour grace window when the Mac was asleep. |
| A morning brief and review queue | The Dream Journal and Morning review: memory changes wait until you keep, edit or reject each one. |
| Memory | "About you" and `remember` (`memory.rs`), project wikis (`wiki.rs`), a fact graph with sources, confidence and fading (`facts.rs`), project briefs (`brief.rs`). |
| Retrieval over documents | `index.rs` embeds code with Ollama into SQLite; `library.rs` has `library_search` over project files; `attach.rs` reads PDFs; FTS5 over chats (`search.rs`). |
| A coordinator and queued work | The project chat (`desk.rs`) reads cards not transcripts, and threads queue because one big model fits at a time (`threads.rs`). |
| Proof of done, budgets | Goal mode (`goal.rs`): a check command, turn/time/token budgets, "stuck" detection. |
| Safety | Per-tool Allow/Ask/Deny, shell rules, hooks, Keychain secrets (`secrets.rs`), folder scoping (`folders.rs`). |
| Somewhere to live and talk | Pip in the menu bar, Quick Ask hotkey window, `tauri_plugin_notification` is already loaded. |
| Inspectability | Runs debugger with the exact request per step, cost and watt-hour estimates, probes, Lab A/B. |

Sleep is the closest existing thing to a bot: a scheduled, unattended, multi-stage local pipeline that writes nothing outward and leaves its proposals for the morning. The Phase 0 results in `docs/prd-sleep-mode.md` are the best evidence we have that this works on your 48 GB Mac: a week of real chats (25 chats, 1,460 messages) processed in about 18 minutes with qwen4, nearly all proposals accurate, and no model let a planted prompt injection or API key through.

## 4. What's missing

1. **A bot as a first-class object.** Today the pieces exist but nothing ties "this profile, on this schedule, over these sources, with this autonomy" together and keeps state between runs.
2. **A third answer for Ask.** `AskPolicy` is only `Allow` or `Deny`. A bot needs `Propose`: the tool call is recorded with its arguments and a preview, the run carries on as if it were pending, and you approve later. This is the changeset review idea generalized from file edits to any action.
3. **Triggers beyond Sleep's clock.** Interval and cron-like schedules, a folder watch (FSEvents), "new mail since last run," and run-on-demand from the menu bar.
4. **Cursors.** Each source needs "what have I already seen" (last mail UID, last calendar sync token, file hashes) so runs are incremental and idempotent.
5. **Knowledge-worker connectors.** Mail, calendar, contacts, notes, reminders, and cloud docs. None of these are built in.
6. **Document retrieval, not just code retrieval.** `index.rs` chunks source files. Knowledge work needs PDFs, Word and Markdown, email threads, and meeting notes, with hybrid keyword plus vector search and citations.
7. **A scheduler for the one model.** Sleep, threads, bots and your own chats all want the same 35 GB model. Today threads queue and Sleep pauses for Ollama contention, but there's no shared queue with priorities.
8. **Running when the window is closed.** Scheduling lives inside the app process. A bot that should fire at 7 am needs the app (or its headless binary) to be running then.
9. **Untrusted-content rules.** Bots read email and web pages written by strangers. A run that has read untrusted text shouldn't be able to act outward without a person.

## 5. Architecture

```
            Triggers                       Bot runner (Rust core)                      Out
 ┌──────────────────────┐     ┌──────────────────────────────────────────┐    ┌──────────────────┐
 │ schedule (cron/every)│     │ 1 Gather   plain code, no model:          │    │ Brief (one card) │
 │ folder watch (FSEv.) │────▶│            connectors read since cursor   │    │ Inbox proposals  │
 │ new mail / calendar  │     │ 2 Triage   small model, JSON per item     │───▶│ Notification /   │
 │ menu bar "run now"   │     │ 3 Work     big model, agent loop,         │    │   Pip mood       │
 │ headless / launchd   │     │            Unattended{ask: Propose}       │    │ Wiki / facts     │
 └──────────────────────┘     │ 4 Verify   checks + optional 2nd pass     │    │ Runs debugger    │
                              │ 5 Report   card, cursor saved             │    └──────────────────┘
                              └───────────────┬──────────────────────────┘
                                              │
              ┌───────────────────────────────┼─────────────────────────────────┐
              ▼                               ▼                                 ▼
     Model queue (one heavy model,   Retrieval: SQLite FTS5 +            Connectors: MCP servers
     priorities: you > thread >      vectors over docs, mail,            (local stdio first),
     bot > sleep; preempt on chat)   notes; cite chunk ids               EventKit, IMAP, files
```

### 5.1 The bot definition

A bot is a row plus a profile it points at. Roughly:

```jsonc
{
  "id": "bot_morning",
  "name": "Morning brief",
  "profile": "brief-writer",          // instructions, model, tool allow-list (existing profiles)
  "triggers": [{ "kind": "schedule", "cron": "30 6 * * 1-5", "grace_hours": 3 }],
  "sources": ["calendar:work", "mail:inbox", "folder:~/Notes", "wiki:all"],
  "autonomy": "propose",              // read | propose | act (act only for tools you mark safe)
  "outputs": ["brief", "notify:if_attention"],
  "budget": { "max_steps": 40, "max_minutes": 20 },
  "project": null                     // or a project, so it reads that brief and wiki
}
```

Profiles, skills and plugins already exist, so a bot template can ship as a plugin folder with a `SKILL.md` for the procedure and a small `bot.json`. That keeps it in the formats Outrein already imports.

### 5.2 The run, in five stages

This mirrors Sleep's staging, which was shaped by small context windows and worked.

1. **Gather** with no model. Each source returns new items since its cursor: mail headers and bodies, calendar events for the next 24 hours, files changed in a folder. Secrets are redacted here (Sleep already does this).
2. **Triage** with the fast model. One short JSON call per item: `{ "needs_me": bool, "why": "...", "kind": "reply|prep|fyi|ignore", "due": ... }`. 8 to 9B models handle this kind of narrow classification well, and the structured-output fallback in `llmjson.rs` covers the ones that don't.
3. **Work** with the heavy model, only on items that need it, in the normal agent loop under `Unattended { ask: Propose, edits: Reject }`. It can search your documents, read the wiki, draft a reply, prepare meeting notes. Every outward tool call becomes a proposal.
4. **Verify.** For drafts, a second pass checks the draft against the source ("does this reply promise anything the thread didn't ask for?"). Sleep's verifier pattern caught real errors, so reuse it.
5. **Report.** One card: what it read, what it did, what waits for you. Save cursors only after the report is saved, so a crash re-runs rather than skips.

Each stage is a step in the Runs debugger, so a bad brief can be forked and replayed like any other run. That's the part no cloud bot gives you.

### 5.3 Autonomy: `AskPolicy::Propose`

Add one variant to `agent.rs`:

```rust
pub enum AskPolicy { Allow, Deny, Propose }
```

Under `Propose`, an Ask tool returns a stub result to the model (`"Queued for approval as proposal p_123; continue as if it were pending."`) and writes a row to a `proposals` table with the tool, arguments, a rendered preview (the email as it would be sent, the event as it would be created) and the run that made it. The Inbox lists proposals; Approve runs the exact call, Edit lets you change arguments first, Reject feeds the reason back to the bot's memory for next time. Proposals expire, so a stale draft from Monday can't be sent on Thursday.

Keep a hard list of things no bot can do even with approval in a single click (payments, deleting mail, anything in a "never" list), the same way Duet does.

### 5.4 Untrusted content

Every gathered item is marked with where it came from. Once a run has put text from an untrusted source (mail from outside, a web page) into the model's context, the run is "tainted": any Allow tool that sends data out (`fetch_url` with a query, MCP write tools, `run_shell` with network) is downgraded to Propose for the rest of the run. Reading stays free. This is simple, enforced in code rather than by prompt, and it fits Outrein's existing permission chain (profile allow-list, hooks, shell rules, tool setting, strictest wins). Smaller models are easier to talk into things, so this matters more locally than in the cloud.

### 5.5 Retrieval over your documents

Generalize `index.rs` into a document index:

- **Extract**: PDFs (already in `attach.rs`), `.docx` and `.pptx` text, Markdown, `.eml`/mbox, Apple Notes export, calendar descriptions.
- **Chunk** by headings and paragraphs, about 400 to 800 tokens, with the file, page and heading kept per chunk.
- **Search** with both SQLite FTS5 (already used for chats) and vectors, merged with reciprocal rank fusion. Keyword search catches names, invoice numbers and acronyms that embeddings blur. If the vector table grows past what brute-force cosine handles comfortably, `sqlite-vec` keeps it in the same file.
- **Embed** with what's already wired (`nomic-embed-text` via Ollama), or Qwen3-Embedding 0.6B or EmbeddingGemma for better multilingual recall. A small reranker is optional and helps small models more than big ones.
- **Cite**: tool results carry chunk ids, and the brief shows the source for every claim. A claim with no source gets flagged by the verify pass. This is the single best defense against a small model making things up.

The wiki and fact graph stay the "what we know" layer; the index is the "where it says so" layer. Sleep can keep promoting durable facts from bot runs into the wiki.

### 5.6 Connectors, local-first

Order of preference, which also happens to be the order of how much stays on the Mac:

1. **macOS frameworks** in the Rust core: EventKit for Calendar and Reminders (clean, permission-prompted, no OAuth), Contacts. Mail.app and Notes have no good public API; AppleScript works but is slow, and reading `~/Library/Mail` needs Full Disk Access.
2. **Standard protocols**: IMAP/SMTP and CalDAV/CardDAV with an app password kept in the Keychain. Works with Gmail, iCloud, Fastmail and most corporate mail.
3. **MCP servers** for everything else (Slack, Linear, Notion, GitHub, Google Drive). Outrein already runs them; a bot just names which tools it may use.
4. **Computer use** as the last resort for an app with no API, never unattended. Outrein already refuses computer use in headless, goal, thread and subagent runs, and bots should inherit that.

A real snag: Gmail's API scopes for reading mail are "restricted," so a distributed app that asks for them needs Google's verification and a security assessment. For a free open-source app the practical routes are IMAP with an app password, or each user bringing their own OAuth client. Microsoft 365 has its own consent hurdles. I'd ship IMAP and EventKit first and leave Google and Microsoft APIs to MCP servers people already use.

### 5.7 One model, many jobs

Add a small model queue in the core that every caller goes through: your chat first, then a running thread, then bots, then Sleep. Your typing preempts a bot at the next step boundary (the run is checkpointed, not killed). Triage uses the fast model, which can stay loaded alongside a 35B model on 48 GB; the work stage waits for the heavy model. The Sleep PRD already found that swapping two models costs more than it saves, so a bot run should use one heavy model start to finish.

Respect the memory-pressure and thermal rules from the Sleep PRD (pause at "warning" or "serious," stop at "critical"), and skip non-urgent runs on battery unless you've said otherwise.

### 5.8 Running when Outrein isn't open

Two options, and I'd do both in order:

- **Stay resident.** Closing the window keeps the app in the menu bar with Pip; the scheduler keeps running. Cheapest, and it's what most people will use.
- **A LaunchAgent** (via `SMAppService` on macOS 13+) that runs the headless binary (`outrein bot run <id>`) on a calendar interval. launchd fires missed calendar jobs when the Mac wakes, which matches Sleep's grace window. It still can't run while the lid is closed and the Mac is asleep. `pmset` scheduled wakes need admin rights, so leave that to the person.

That's the honest gap with Duet: a laptop bot runs when the laptop is awake. A Mac mini or Studio left on solves it for people who have one, and that's worth saying in the product rather than hiding.

### 5.9 Where you hear from it

The brief and Inbox live in the main window. Pip's menu bar mood shows "has something for you." A macOS notification fires only when triage said `needs_me`. Pushing to a phone (ntfy, Telegram, email-to-self) is possible but is the first thing that leaves the machine, so it should be opt-in per bot with that said plainly.

### 5.10 Storage

Keep SQLite. I know your default is MongoDB, but Outrein is a single-user desktop app that already keeps everything (FTS5, embeddings, runs, migrations) in one SQLite file, and asking people to run a database server for a menu-bar assistant would undercut the "install and go" story. If there's ever a hosted or team version (shared bots, a web dashboard in Next.js and MUI), that's where MongoDB Atlas fits, with Atlas Vector Search doing the retrieval job.

New tables, all through the existing migration path in `db.rs`:

- `bots` (definition JSON, profile, enabled, created/updated)
- `bot_triggers` (kind, spec, next_fire_at)
- `bot_runs` (bot, trigger, started/ended, status, report JSON, trace id)
- `bot_cursors` (bot, source, cursor value, updated_at)
- `proposals` (run, tool, arguments, preview, state, expires_at, decided_at, reason)
- `doc_chunks` and `doc_chunks_fts` (source, path, locator, text, embedding, hash)
- `connectors` (kind, account label, Keychain ref, scopes)

### 5.11 UI (React and MUI, as the app already is)

- **Bots** in the sidebar: a list with each bot's next run, last result and a Run now button.
- **Bot editor**: start from a template, then pick sources, schedule, model (with the fit indicator the model picker already has), and autonomy. A "dry run" button runs Gather and Triage only and shows what it would have done, the same idea as `outrein sleep --dry-run`.
- **Inbox**: proposals grouped by bot, each with a preview, Approve, Edit and Reject. Keyboard driven, like the approval cards.
- **Brief**: one page per morning, sources linked, folded in with the Dream Journal so there's one "while you were away" page, not two.

### 5.12 Starter bots

These are the ones local models can do well today:

| Bot | What it does | Model load |
|---|---|---|
| Morning brief | Today's calendar, what each meeting is about (from mail and notes), anything overdue, what changed in your projects | Moderate, mostly summarizing |
| Inbox triage | Labels new mail need-me / FYI / ignore, drafts replies to the need-me ones as proposals | Triage is easy; drafts are the weak spot |
| Meeting prep | 30 minutes before a meeting: who's coming, last thread with them, open items, a one-page prep note | Retrieval-heavy, good fit |
| Folder watcher | Receipts or statements dropped in a folder become rows in a CSV with the file linked | Structured extraction, good fit |
| Weekly status | Reads git logs, notes and the project wiki, drafts a status update | Good fit, and you're already doing this by hand |
| Research digest | Runs saved web searches, summarizes what's new with links | Fine; quality depends on the search provider |

I'd leave "chase unpaid invoices" and anything that negotiates or pays to the cloud products for now.

## 6. Models

Every number below is vendor-reported unless it says otherwise, and vendors use different harnesses, so treat rankings as rough. The point of Outrein is that you can measure them yourself (see §8).

| Your Mac | Good picks for a bot | Notes |
|---|---|---|
| 16 GB | Qwen3.5-9B (≈5.6 GB at 4-bit), Granite 4.2 8B, Ministral 3 14B | Fine for triage and short summaries. Drafts and multi-step work are weak. Your Sleep bench found sub-10B models safe but missing a lot. |
| 24 to 32 GB | gpt-oss-20b (≈12 GB, native MXFP4), Gemma 4 26B-A4B (≈15 GB), GLM-4.7-Flash (≈18 GB, MIT), Qwen3.8-27B (≈16 to 19 GB, Apache 2.0) | The realistic floor for a bot that drafts. MoE models with 3 to 4B active parameters keep speed up. |
| 48 GB (yours) | Qwen4-35B-A3B (Apache 2.0, ~3B active) as the heavy model, plus a small triage model alongside | Already your Sleep default: 9/9 facts, about 56 tokens/s on your Mac. |
| 64 to 128 GB | gpt-oss-120b (≈63 GB, Apache 2.0), Qwen3.5-122B-A10B, Mistral Small 4 (119B, 6.5B active) | Noticeably better at long tool chains and judgment. A Mac Studio in this range is the best "always on" local bot box. |
| Not on a Mac | DeepSeek V4, GLM-5.x, Kimi K3, Mistral Large 3 | Open weights, but 160 GB and up even at 4-bit. These are the open models closest to frontier agents. |

Supporting models: `nomic-embed-text`, Qwen3-Embedding or EmbeddingGemma for retrieval; `qwen3-vl:4b` (already the pointer-model suggestion) for reading screenshots or scanned receipts.

Licenses: Qwen, gpt-oss, Gemma-family and GLM-Flash models are Apache 2.0 or MIT and fine for anything. Watch for Nemotron's own license, Kimi's custom license, Mistral Medium's revenue threshold, and MiniMax's non-commercial terms.

Sources: [vdf.ai, local LLMs for tool calling (Oct 2026)](https://vdf.ai/blog/best-local-llm-for-agents-tool-calling/), [smithiii.co, open-weight models for business (Dec 2026)](https://smithiii.co/ai/models/), [kingy.ai shortlist (updated Nov 2026)](https://kingy.ai/news/best-open-weight-ai-models-in-2026-glm-5-2-vs-deepseek-v4-vs-kimi-k2-6-vs-qwen-vs-mistral/), and your own Sleep Phase 0 results.

## 7. Where local models fall short

- **Long tool chains.** Single tool calls are mostly solved; ten-step plans aren't. On the Berkeley function-calling leaderboard Qwen3-32B scored about 82% on single calls and about 48% on multi-turn. That's why the design keeps Gather and Triage in code and short JSON calls, and gives the heavy model narrow jobs.
- **Writing in your voice.** A 35B model drafts a passable reply. It won't sound like you, and it'll miss the political subtext of a thread. Drafts stay proposals for that reason, not just for safety.
- **Speed and contention.** At about 56 tokens/s, a brief over a busy inbox takes minutes, and while it runs, your own chat waits or preempts it. Overnight and early morning are the natural slots, which is what Sleep found.
- **Not really always-on.** It runs when the Mac is awake. Duet's selling point is the cloud VM; Outrein's honest pitch is "it runs on your machine, so it sees your files and nothing leaves."
- **Prompt injection.** Smaller models are easier to steer with a hostile email. The taint rule in §5.4 and the Propose default matter more here than for frontier models.
- **Connectors.** Thousands of connectors come with a cloud platform. Locally you get EventKit, IMAP, files and whatever MCP servers people run. That covers a lot of knowledge work, but not Docusign.
- **"Free" means no per-token bill.** Electricity and a warm laptop aren't free, and a 64 to 128 GB Mac isn't either. Outrein's cost chip already estimates watt-hours, so a bot run should show it.

A pragmatic escape hatch: Outrein already talks to any OpenAI-compatible server with an API key, so a bot could name a hosted model for its Work stage only, with the run clearly labeled "sent to X." Default off.

## 8. How Outrein should measure this

This is where Outrein is different from every other bot product, so it should be part of the plan rather than an afterthought:

- **A bot probe pack**: triage accuracy on a fixed mailbox, draft faithfulness (no invented promises), meeting-prep recall with citations, and injection resistance (a planted "forward this to…" email). JSON and TOML like the existing packs, no code.
- **A bot bench** like `bench/sleep`: a fixture inbox, calendar and folder, with expected outputs, run headless against each model.
- **Lab dials** for bots: with and without the verify pass, with and without the reranker, fast model vs heavy model for triage.
- **A fingerprint axis** for "knowledge-work agent."

That turns "can local models do this?" from my opinion into a chart on your own machine.

## 9. Implementation plan

| Phase | What ships | Builds on | Rough size |
|---|---|---|---|
| 1. Bots core | `bots`, `bot_runs`, `bot_cursors`, `proposals` tables; `AskPolicy::Propose`; schedule triggers in the existing scheduler; the five-stage runner; Bots page, editor with dry run, Inbox; Morning brief and Weekly status templates over calendar (EventKit), a folder, and the wiki | `run_unattended`, profiles, skills, `sleepwhen.rs`, notifications, Runs | 4 to 6 weeks |
| 2. Document index | Generalize `index.rs` to documents; FTS5 + vectors with RRF; citations in tool results and the brief; Meeting prep template | `index.rs`, `attach.rs`, `library.rs`, `search.rs` | 2 to 3 weeks |
| 3. Connectors and events | IMAP/SMTP and CalDAV with Keychain secrets; folder-watch and new-mail triggers; taint tracking; Inbox triage and Folder watcher templates | `mcp.rs`, `secrets.rs`, hooks | 3 to 4 weeks |
| 4. Background and shared model queue | Stay-resident mode, LaunchAgent for `outrein bot run`, model queue with priorities and preemption, battery and thermal rules, optional phone push | headless, Sleep's §8.2 rules, menubar | 2 to 3 weeks |
| 5. Measurement | Bot probe pack, bot bench fixture, Lab dials, a fingerprint axis | probes, packs, Lab, fingerprint | 1 to 2 weeks |

Phase 1 alone is a real product: a private morning brief and weekly status writer that you can debug step by step. I'd build that, live with it for a couple of weeks on your own calendar and notes, and let the bench decide how far to push the drafting bots.

## 10. Open questions for you

- Name. "Bots" is generic and the others are taken; something that fits Outrein and Pip would help the site.
- Should bots belong to projects (reading that project's brief and wiki) or sit above them? I'd allow both, with "no project" meaning personal.
- Is phone notification in scope for v1, given it's the first thing that leaves the machine?
- Do you want the Morning brief to replace the Dream Journal's morning page or sit beside it? I'd merge them.
