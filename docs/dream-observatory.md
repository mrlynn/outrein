# Dream Observatory knowledge browser

Open **Memory › Dreams → Knowledge → Record list** to inspect the desktop app's saved knowledge across nights. Search text and source titles; filter by record kind, project, or originating night. Select a record for source conversations, message links, file references, review status, wiki location, and the originating night.

The browser reads existing SQLite records. It does not mark nights reviewed or change knowledge. Refresh reloads the collection. Facts retain their original night and last-seen date; the origin filter is not a complete history of every later confirmation. Saved memories and historical proposals are separate records. Rolling chat digests are current snapshots, not versioned nightly summaries.

## What Sleep does

Sleep reads new conversation material, summarizes chats, consolidates project facts, checks claims, updates enabled project wikis, and proposes personal memory changes. It retains provenance, confidence, and fact lifecycle states. Approved memories and project knowledge can then help future chats.

The browser exposes three paths:

- **Saved knowledge:** facts, accepted memories, memory review history, night reports, and rolling chat summaries.
- **Suggested connections:** up to twelve related active facts for the selected fact, including other projects and nights. Similarity uses compatible embeddings, otherwise word overlap. These links are calculated when requested; they are not persisted hypotheses or evidence of causation.
- **What enters context:** a current preview of memory/personal instructions, the sleep note, project instructions/files, brief, and wiki index, built with the same functions used by chat. Choose a project and context window. This excludes the remaining harness prompt, tools, skills, and conversation, and is not an audit of a historical model request. Full wiki pages and facts may be retrieved through tools rather than included automatically. Pending proposals and rolling chat digests are not automatically injected.

The browser preview uses explicitly labeled sample nights. Live similarity and prompt contents require the Tauri desktop backend. No additional database or migration is required.

## Nightly synthesis

After a completed consolidation pass saves its facts, Sleep can run one bounded model pass to propose up to three cross-project ideas. The stage uses the selected sleep model, respects project selection, project/chat exclusions, waking cancellation, and the remaining night budget (with a 90-second maximum). It considers up to eighteen active, non-faded facts, balancing projects within a 6,000-character evidence budget. Existing facts from earlier nights are eligible. A fingerprint of the selected evidence and model skips repeated synthesis of an unchanged input set.

Each saved idea requires a title, explanation, suggested experiment, uncertainty, and two to six valid fact IDs spanning at least two projects. Unknown IDs, single-project claims, redacted output, and duplicate evidence sets are rejected. These checks validate provenance; they do not prove the hypothesis. The model may return no ideas.

Ideas are saved in SQLite `sleep_ideas`, including immutable fact/source snapshots, the generating model, originating night, and review state. Open **Memory › Dreams → Ideas** to inspect, keep, dismiss, or reopen them. The Chronicle shows the three newest non-dismissed ideas. Source chats and originating nights are linked. Missing or retired supporting facts are flagged when reading an idea. Deleting a night removes its ideas. Evidence-set deduplication also prevents dismissed ideas from being regenerated from the same facts.

Keeping an idea includes its hypothesis, suggested experiment, uncertainty, and cited facts (with project, chat, message, and wiki references) in subsequent chat turns for its cited projects. This uses 8% of the model window, capped at 2,000 estimated tokens; whole records that do not fit are omitted, newest first. Evidence excerpts are bounded. Pending/dismissed ideas and ideas whose evidence is missing, changed, retired, or faded are excluded. Review state and evidence are checked each turn, so dismissing removes the idea on the next message. Existing conversation messages are not erased. The Observatory context preview and project context meter use the same builder. Keeping does not modify code or approve memories. Live model output requires a desktop Sleep run with eligible facts across projects. The browser preview displays one explicitly illustrative example. A synthesis failure is recorded in the night's report and summary without discarding completed fact/wiki work.

A historical context audit would additionally require recording the actual assembled prompt or its provenance at each model request.

When a chat draws on a kept idea, its context instructs the model to cite every supporting fact with the supplied Markdown source link and include the saved uncertainty in the same response. Source URLs are resolved from actual message ownership; deleted messages fall back to an existing source conversation, and unavailable sources have no fabricated link. Clicking a citation in a main chat opens the source conversation at its message. Inline citations are a model instruction. To ensure sources and uncertainty remain visible when a model omits them, Outrein also appends a clearly labelled “Kept idea context” section to each completed, nonempty main-chat reply that received kept ideas. It records the exact supplied context snapshot, including evidence links and uncertainty; it does not claim every idea was used or every answer claim is verified. The section is persisted with the reply, and earlier replies are not rewritten. Token probabilities are omitted for these combined model/app replies.

## Turn kept ideas into tasks
Kept cards in the Observatory and Chronicle offer **Turn into task**. Choose one of the cited projects, edit the title and experiment, and save a **draft task**. The existing project Threads list shows the task, its full brief, evidence links, source-night/idea identifiers, and uncertainty. Stale evidence is explicitly flagged. The task keeps a snapshot even if the idea or source facts later change.
Drafts never enter the automatic queue. **Run Now** starts them explicitly and creates an isolated worktree for Git-backed projects. Saving the same idea for the same project returns the existing task; another cited project can have its own task. Preview cards cannot create real tasks.

## Navigable knowledge graph

The navigable graph is the default **Memory › Dreams → Knowledge** view in the desktop app. Choose **Record list** for the searchable provenance list, or **What enters context** for the prompt-layer preview. The earlier constellation prototype has been removed. Use the default graph to explore saved memories, historical memory proposals, facts, synthesis thoughts, evidence snapshots, suggested experiments, source conversations, projects, and originating nights. Collection edges organize records; they do not assert semantic support. Thought evidence snapshots remain distinct from current facts, including missing or outdated evidence. Context nodes show the actual current prompt-builder output for the selected project and context window, including empty/disabled layers; individual record inclusion is not inferred by text matching. This is a current preview, not a historical prompt audit.

Search jumps to any loaded record, including disconnected records. Expand reveals up to twelve connections at a time; reveal more, collapse a branch, or use Back to retrace inspection. Sources open their recorded conversation rather than guessing message ownership. Refresh reloads records, thoughts, and context. Thought/context failures are shown independently so the remaining graph is usable. The browser-only preview remains an explicitly illustrative walkthrough; it does not read the desktop database.
