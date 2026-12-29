# Project wiki

A project can keep a wiki: Markdown pages that the model reads before it works and updates as it learns. The idea comes from Andrej Karpathy's [LLM wiki](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f). The model doesn't reread raw material in every chat. It files what it learns into short pages and keeps an index of them. A small context window then pays for the index and the few pages a task needs.

## Turning it on

New projects start with their wiki on and a brief (`pages/brief.md`) that every chat reads first (see `docs/plan-projects-redesign.md`). The project page loads that wiki once for the tab count and the Wiki card. For an older project, open its page and click **Start a wiki** on the Wiki card; saving its brief also starts it. **Turn off the wiki** keeps its pages. From the command line:

```sh
outrein wiki on "Breakout Game."
outrein wiki add "Breakout Game." notes.pdf design.md   # sources to ingest
outrein wiki show "Breakout Game."
outrein wiki read "Breakout Game." pages/overview.md
outrein run --project "Breakout Game." -m ollama::qwen4:latest "How does scoring work?"
outrein list projects
```

## Layout

Each wiki lives in the app's data folder, `<data dir>/wikis/<project id>/`, so it never mixes with your code. **Show in Finder** opens it, and you can point Obsidian at it.

| File | Who writes it | What it holds |
| --- | --- | --- |
| `SCHEMA.md` | You (via **Rules**) | The conventions. A copy that differs from the default goes in the prompt. |
| `index.md` | `wiki_write` | One line per page, grouped under `## Category`: `- [Title](pages/x.md) — summary`. |
| `log.md` | the app | Append-only lines like `## [2026-12-14] create \| pages/x.md — summary`. |
| `pages/**.md` | the model, or you | The wiki. Paths are lowercase slugs, and the first `# ` line is the title. |
| `sources/*.md` | you (**Add sources…**) | Raw material as text, with PDFs extracted. The model reads these but never changes them. |

## What the model gets

In a chat inside a project whose wiki is on, the system prompt says how to use the wiki and includes the index (up to 4,000 characters). The model also gets three tools, all set to Allow by default (Settings › Tools):

- `wiki_read page`: reads a page, a source, `index.md`, `log.md` or `SCHEMA.md`.
- `wiki_search query`: returns lines in pages and sources that contain every word.
- `wiki_write page content summary [category] [mode]`: creates or replaces a page (or appends with `mode: append`), updates its index line and logs it. It can't write under `sources/` or outside the wiki.

The prompt tells the model to read the pages that bear on a task first and to file what will still matter later. If the files show a page is wrong, it fixes that page in the same turn.

## Karpathy's three operations

- **Ingest**: after **Add sources…**, click **Ingest in a new chat**. That opens a project chat with a ready-made prompt. The model reads each source, writes a summary under `pages/sources/` and updates the pages the source touches.
- **Query**: ask in any project chat. The model reads the index and pages first.
- **Lint**: **Check the wiki** opens a chat that looks for contradictions, stale claims, pages missing from the index, missing pages and missing links, then fixes them.

## Editing by hand

Open any page from the Wiki card to read it as Markdown, edit it, or delete it. Saving goes through the same path as `wiki_write`, so the index and log stay correct.
