# Good first issues

These are scoped starter tasks grounded in the current tree. Each one names files, a change, and how to tell it is done. Paste them as GitHub issues, or print `gh issue create` commands with:

```sh
node scripts/good-first-issues.mjs
```

Do not run that script against GitHub unless you mean to open the issues.

Labels below are suggestions. Create `good first issue` on the repository if it is missing.

---

## 1. Add a site docs page for Activity

**Labels:** `good first issue`, `documentation`

**Why:** Activity shipped in the app ([docs/activity.md](../activity.md), `src/components/ActivityView.tsx`), but the marketing docs in `site/src/lib/docs.ts` have no Activity page. Running now is mentioned on [the menu bar page](../../site/src/content/docs/menu-bar.mdx).

**Do:**

- Add `site/src/content/docs/activity.mdx`, following an existing page such as `listen.mdx`.
- Register it in `site/src/lib/docs.ts` and in `CONTENT` in `site/src/app/docs/[slug]/page.tsx`.
- Cover Running, Needs you, Done, quit confirm, and the limits in `docs/activity.md` (Lab, bake-off, and Ollama downloads have no Stop yet).

**Done when:** `/docs/activity` builds, appears in the docs sidebar, and matches `docs/activity.md`. No invented features.

---

## 2. Add a site docs page for Auto

**Labels:** `good first issue`, `documentation`

**Why:** [docs/auto.md](../auto.md) describes Auto: Pip picks a model on this Mac. The site glossary and chat docs never mention that picker. The word Auto on the site currently means tool-calling mode or appearance.

**Do:**

- Add `site/src/content/docs/auto.mdx` from `docs/auto.md`.
- Register it in `docs.ts` and `[slug]/page.tsx`.
- Link it from Chat and from the glossary (see issue 5).

**Done when:** `/docs/auto` builds and states that Auto stays on this Mac, leaves remote servers alone unless allowed, and never picks Ollama cloud models.

---

## 3. Document backup on the site

**Labels:** `good first issue`, `documentation`

**Why:** [docs/backup.md](../backup.md) covers `.outreinbackup`, restore, and Start fresh. `site/src/content/docs/settings-and-privacy.mdx` does not mention Your data. The CLI table on the site omits `backup`.

**Do:**

- Add a short **Your data** section to `settings-and-privacy.mdx`, or a dedicated `backup.mdx` registered like the other docs.
- Say models and saved keys stay out, the file is not encrypted, and restore never deletes: old data is set aside.

**Done when:** a reader of the site docs can find backup, restore, and Start fresh without opening the GitHub `docs/` folder.

---

## 4. Add missing commands to the site CLI table

**Labels:** `good first issue`, `documentation`

**Why:** `site/src/content/docs/cli.mdx` lists many commands. [docs/headless.md](../headless.md) also documents `route`, `recipe export|import`, and `backup save|check|restore`. `src-tauri/src/headless.rs` dispatches those names. `outrein tui` is in [docs/tui.md](../tui.md).

**Do:** add rows for `route`, `recipe`, `backup`, and `tui` to the table in `cli.mdx`, with one accurate sentence each.

**Done when:** those four appear in the site table and match the repo docs.

---

## 5. Glossary entries for Auto, Activity, and backup

**Labels:** `good first issue`, `documentation`

**Why:** `site/src/content/glossary.ts` has `running-now` and `recipe`, but not Auto (the model picker), Activity, or backup.

**Do:** add three terms with stable ids, definitions that match the app, and links to the new docs pages if those exist. Keep ids stable; other pages may link to `/docs/glossary#<id>`.

**Done when:** the glossary page and search include the three terms, and Auto is clearly the model picker, not tool-calling Auto.

---

## 6. Fix the stale opening of docs/headless.md

**Labels:** `good first issue`, `documentation`

**Why:** [docs/headless.md](../headless.md) still opens with: the first argument is `run`, `probes`, `lab`, `card` or `list`. The same file later documents `import`, `listen`, `prove`, `kits`, `route`, `recipe`, and more. `headless.rs` lists the real command names.

**Do:** rewrite the first paragraph so it matches the command table in that file. Leave the rest of the page unless a sentence is also stale.

**Done when:** the opening no longer claims only those five commands.

---

## 7. Show dark recipe screenshots in the README

**Labels:** `good first issue`, `documentation`

**Why:** the Recipes section of `README.md` only embeds light shots (`gallery-light.png`, `builder-filled-light.png`, and others). Matching dark files already exist under `docs/screenshots/recipes/`.

**Do:** add the dark image beside or under each light one, the way Activity and first-run screenshots already do.

**Done when:** every recipe screenshot in the README has a light and a dark file that exists on disk.

---

## 8. Mention the Auto model picker in the site chat docs

**Labels:** `good first issue`, `documentation`

**Why:** `site/src/content/docs/chat-and-agents.mdx` says to pick a model with ⇧⌘M or the model pill. It does not say that new chats start on Auto once two or more local chat models are available ([docs/auto.md](../auto.md)).

**Do:** add a short paragraph and a link. Do not describe tool-calling Auto here.

**Done when:** the chat docs name Auto, say a model you pick yourself wins, and link to the Auto page or `docs/auto.md`.

---

## 9. Add a site docs page for mentions

**Labels:** `good first issue`, `documentation`

**Why:** [docs/mentions.md](../mentions.md) documents typing `@` for assistants, files, folders, project files, and recipes. The site chat docs do not cover it.

**Do:** add `mentions.mdx`, register it, and link it from Chat. Keep the limits: a mentioned recipe does not start a guided run.

**Done when:** `/docs/mentions` builds and matches `docs/mentions.md`.

---

## 10. Stop a Lab run from Running now

**Labels:** `good first issue`

**Why:** `src-tauri/src/lib.rs` starts a Lab job with `activity::begin(activity::Kind::Lab, …)` and never calls `stop_with` or `stop_flag`. `src/components/LabView.tsx` shows **Running…** and no Stop. The site menu-bar docs say Lab tests have no Stop yet. Recall already uses `stop_flag` (`cancel_recall_map`).

**Do:**

- Give the Lab loop a cancel flag, checked between trials.
- Call `.stop_flag` (or `.stop_with`) on the activity job.
- Add **Stop** on the Lab screen if that is the smallest honest UI, and make Running now / Activity Stop work.
- Add a Rust test that a cancelled Lab run ends without writing a finished experiment as success.

**Done when:** Stop on Running now ends a Lab run, the Lab screen can start another, and CHANGELOG / menu-bar docs no longer say Lab cannot be stopped.

**Note:** add the `mac-ci` label if you touch macOS-only code. Lab itself is not macOS-only.

---

## 11. Stop a bake-off from Running now

**Labels:** `good first issue`

**Why:** `src-tauri/src/bakeoff.rs` lists `Kind::Bakeoff` with no stop hook. `src/components/BakeoffView.tsx` shows **Running…** and no Stop. The menu-bar docs say bake-offs have no Stop yet.

**Do:** the same shape as issue 10: cancel between models, wire Activity Stop, add a test.

**Done when:** Stop ends a bake-off, leftover temporary workspace copies are cleaned up the way a finished bake-off already cleans them, and the docs are updated.

---

## 12. Stop an Ollama pull from Running now

**Labels:** `good first issue`

**Why:** built-in engine downloads call `.stop_with` (`engine_cancel_download`). `pull_model` in `src-tauri/src/lib.rs` lists `Kind::Download` with no stop. `Ollama::pull` in `src-tauri/src/ollama.rs` streams `/api/pull` with no cancel flag. The menu-bar docs say Ollama downloads have no Stop yet.

**Do:**

- Let the pull loop abort when a flag is set, the way chat streams already watch `cancel` in `ollama.rs`.
- Wire Activity Stop and a Stop on the download UI if one is missing.
- Test against the fake Ollama server already used in Rust tests. No network.

**Done when:** Stop cancels an Ollama pull, a partial download does not show as a finished model, and the docs are updated.

---

## 13. Stop a probe suite from Running now

**Labels:** `good first issue`

**Why:** `run` for probes in `src-tauri/src/lib.rs` lists `Kind::Probes` without `stop_flag`. `src/components/TestView.tsx` shows **Running…** and no Stop. Recall and prove already cancel.

**Do:** add a cancel flag between probes, wire Activity Stop, and add a Stop on the Test screen. Keep a cancelled suite from being saved as a complete scorecard.

**Done when:** Stop ends a probe run, the Test screen is usable again, and a test covers cancel.

---

## Out of scope for a first issue

Signing with an Apple Developer ID, Ratchet internals (`ratchet*.rs` is off limits to the self-improvement loop), and anything that needs a real model download in CI.
