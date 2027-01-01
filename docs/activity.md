# Activity

Local models are slow. **Activity** is the home for running work: a recipe, an agent run, Model Lab, a download, a dream, an import, or anything else Running now already tracks. Start it, switch chats or screens, and come back to a clear result.

Running now (⇧⌘A, or the line at the bottom of the sidebar) is a compact live list. **See all in Roost** opens [Roost](roost.md), and **All activity** there opens this list. Activity is the walk-away home: what is going, what needs you, and what finished. **Runs** in Model Lab is eval and experiment history, not live work.

Preview: `?preview=1#activity`, `?preview=1#activity-failed`, `?preview=1#activity-quit`.

## The screen

Open it with **All activity** on [Roost](roost.md). The dot on Roost in the sidebar marks unseen finished items and anything waiting for you.

Three sections:

- **Running.** Live progress, the current step, elapsed time, **Stop**, and **Open** to the chat or the page the work is on.
- **Needs you.** A run paused for an approval or a question. **Allow** and **Deny** sit on the row when the ask can be answered there. A recipe waiting for a stage, or paused, offers **Approve** or **Resume**. A plan or a changeset still opens the chat. Memory › Dreams opens when memory changes wait for review.
- **Done.** Newest first, grouped by day. Each row shows the outcome, how long it took, the model, and a one-line result. **Open** goes to the result. A failed run says why in plain words, and **Retry** when that can start again: a chat, a recipe, a goal, or a download.

Search and a kind filter (All, Chats, Recipes, Models, Dreams, Other) narrow the list. ⌘F focuses search. **Clear finished** hides Done. **Undo** brings it back.

Work keeps going when you switch chats or screens. Closing the window leaves Outrein in the menu bar, and the work carries on. The Activity badge still refreshes on its own timer; leaving Activity, or opening another Library page, does not reload the finished list just to change screens. While Activity is hidden, its live poll pauses and catches up as soon as you come back.

## Coming back

When a long task finishes and the window is not focused, Outrein can send a macOS notification. The setting is **Settings › General › Notify me in the background when something finishes or needs me**. Clicking the notification opens the result. Outrein does not bring itself forward on its own.

Chats and recipes still use the reply notification they already had. Other kinds use the same setting.

## Quitting

If quitting would stop running work, Outrein asks first and lists what is going. **Keep working** leaves it running. **Quit** stops it. Esc keeps working.

A run that was still open when Outrein quit shows in Done as **Stopped when Outrein quit**, rather than hanging as running.

## What is kept

Live jobs still come from the same list Running now shows. Finished work is written to `activity_log` (migration 52) so history survives a restart. Downloads, imports, and other jobs that have no run table of their own are kept the same way.

## What Activity covers

Covered, because Running now already tracks them, or Activity adds them:

- Chats, goals, recipe runs, Quick Ask, project answers, calls
- Ratchet and Measure
- Sleep / dreams, and Dream Journal in Needs you
- Model downloads, image-model downloads, listen-model downloads
- Job kits, probes, Lab, bake-off, recall, Before and after, fitness
- Indexing, replay, backup, import
- Recipe runs waiting for approval or paused

Not covered as their own Activity kinds:

- Work that never appears in Running now
- A true re-run of Lab, prove, kits, or a dream from the Done row (Open still goes to the result)
- Import Retry, because the export path is not kept after the import ends
- Download Retry opens Models so you can start the download again; it does not guess which server the model came from
