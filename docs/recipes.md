# Recipes

Recipes turn Outrein into a set of guided, local projects. A recipe is a folder of JSON and Markdown: a manifest, a system prompt, and stage skills. It never carries executable code. The same trust rule as probe packs and plugins applies: text is read, nothing from the folder is run.

The app ships five built-in starters: **Poetry Assistant**, **Meeting notes to action items**, **Learn a topic step by step**, **Careful code review**, and **Letter or email drafter**. Built-ins are read-only and update with the app. They are installed at launch, and listing recipes later leaves the database alone when nothing changed. **New recipe** writes a recipe you own. Duplicate any recipe to make a copy you own.

## What a recipe bundles

- `recipe.json`: id, version, privacy, parameters, tool allow-list, ordered stages, and optional guide fields.
- `prompts/system.md`: the assistant's standing instructions.
- `skills/*/SKILL.md`: one skill per stage, loaded into the prompt for the active stage only.

Built-in starters live in `src-tauri/recipes/` and are compiled into the app. User recipes sit in `<data dir>/recipes/<id>/`. A project can add `.outrein/recipes/<id>/`. Later sources replace the same id, except a built-in id is never replaced. User copies always receive a fresh id (`user.<name>-…`), so they cannot shadow a built-in.

## Guide fields

These fields are optional. Older recipes still load. Missing values get quiet defaults.

| Field | Where | Default |
| --- | --- | --- |
| `summary` | recipe | `description` |
| `duration` | recipe | `A sitting or two` |
| `icon` | recipe | `recipe` (`poetry` for Poetry Assistant) |
| `outcome` | recipe | the summary |
| `starters` | recipe | one **Begin** starter |
| `summary` | stage | `Work through` the stage name |
| `needs` | stage | a short prompt for the Now card |
| `action` | stage | none |
| `chips` | stage | none |

A starter can include a short form (`text`, `textarea`, or `chips`). **Begin** composes the first chat message from those answers, so the person does not have to invent an opening.

Stage labels are shown without a leading number. The meter strip stays visual: filled pips for beats, and a plain hint. Counts stay off the page.

## Gallery, overview, and run

**Recipes** under **Library** in the sidebar and ⌘K opens a gallery of cards: icon, name, one-line promise, about how long it takes, and a quiet stage row. Runs still in progress sit at the top with **Resume**. Each of those cards has a **…** menu with **Delete**. Built-in cards say **Built in** and show a lock. Copies you made say **Yours**. When the shelf grows, All / Built in / Yours keeps it scannable.

**Yours** and **Shared** sit at the top of Recipes. **Shared** fetches `gallery/index.json` from GitHub only when you open that tab, and keeps the last copy for offline use. ⌘F searches the shared list. A card opens the same import preview as a file. The file's sha256 must match the list. Settings › General can hide Shared, so Outrein makes no gallery network calls.

**Export recipe…** is on a recipe's menu in the gallery, in the builder, and in ⌘K. It writes one `.outrein-recipe` file: a zip of the recipe folder with a small manifest (format version, recipe id, name, app version, created date). Built-in recipes can be exported too. The save dialog uses the recipe name as the default file name.

**Import recipe…** is on the gallery and in ⌘K. You can also drop a `.outrein-recipe` file on the window, or double-click one in Finder. Before anything is added, a preview shows the icon, name, promise, stages, tools, and privacy. Tools use plain names. **Add to my recipes** or **Cancel**. If that id is already here, choose **Replace** or **Keep both**. Built-in ids are never overwritten. A file made by a newer Outrein asks you to update.

**Share to gallery…** is on a recipe you own. It exports the file and explains how to submit it with a pull request under `gallery/`. Outrein does not upload recipes. See [gallery/README.md](../gallery/README.md).

**New recipe** on the gallery, or **New recipe** in ⌘K, opens the builder. The form writes the same folder a recipe already uses: `recipe.json`, `prompts/system.md`, and one `skills/*/SKILL.md` per stage. Name, icon, one-line promise, duration, outcome, ways to begin, and stages sit up front. Standing instructions, tools, privacy, and stage ids wait under **More settings**. The gallery card and overview sit beside the form and update as you type. Validate runs as you type, with a plain-language problem next to the field. **Save** stays off while the recipe cannot run. A draft autosaves on this Mac. Leaving with unsaved changes asks first. Deleting a stage can be undone.

**Start from a description** is optional. Write a sentence and the model on this Mac drafts the form. Nothing is saved until you Save. If no model is running, the builder says so and you can still write the recipe yourself.

Clicking a recipe opens its overview, not a chat. The overview says what you will make, lists the stages as a vertical stepper with one sentence each, notes that Sleep and global memory stay out, and offers two or three ways to begin. **Duplicate** is on the card menu and the overview. A copy opens with a name like `Poetry Assistant copy`; **Rename** is on that overview. User recipes also offer **Edit**, **Open folder**, and **Delete**. Delete moves the folder to the Trash, so you can put it back. If that recipe has runs in progress, the sheet says how many and asks whether to keep them (they stay readable) or delete them too. Built-in recipes cannot be deleted. Their card menu offers **Hide**. Hidden starters leave the gallery; **Show hidden (n)** brings the list back, and **Unhide** restores one. Hidden ids stay in settings. Project recipes stay read-only: duplicate one, then edit the copy. If a user recipe fails Validate, it still appears in the gallery with a plain-language problem, and Begin stays off.

A run is a project workspace. The header holds the title (click to rename), a **…** menu with **Delete**, and a stage stepper. Delete asks first. The sheet names the run, says the conversation and stage progress go, and says files the run wrote in a workspace folder stay on disk unless you tick **Also move those files to the Trash**. After delete, Recipes opens again. Finished runs listed under a recipe can be deleted the same way. Done stages can be opened to look back. The **Now** card sits with the conversation, not as a banner over empty space. A recipe with no work surface keeps the chat at a comfortable reading width in the center. Poetry Studio is the work surface beside the chat, and the split can be dragged. The Files pane stays hidden until the chat has files, then docks on the right. Re-opening a run lands on that Now card.

If the person asks to skip ahead, the assistant calls `skip_stage` with `to` set to the stage being taught. Each skipped stage is saved as skipped, the stepper marks those stages skipped rather than done, and the Now card moves to the stage being taught. Opening a skipped stage says that it was skipped.

When edits are waiting, the Now card asks you to review them, with **Approve all** and **Review each**. Typing `approve` in the chat points to those cards. The cards still apply the edits.

## Validate, Preview, Full Run

**Validate** checks the manifest with no model call: schema, stage order, skill files, known tools, starters, and privacy. Recipes that set `localOnly` cannot allow web or shell. The builder uses the same checker, so a recipe that Saves is one Begin can run. Save writes the folder in one swap, so a failed write leaves the previous folder as it was.

**Preview** opens a short run. Poetry Assistant seeds two sample stanzas and scans them with the meter tools, so you can see the strip before a long draft. **See a sample** on the overview starts that preview.

**Full Run** creates a chat, binds the recipe's tools, and saves each stage's artifact in SQLite (`recipe_runs`, `recipe_stage_artifacts`, `recipe_revisions`). You can pause, quit, and resume. Stages with an approval gate wait. Existing runs keep their ids and titles; renaming updates the run and the chat together. No new columns were needed for the guide fields.

## Privacy

A recipe can keep the chat local, refuse web and shell, and leave Sleep and global memory out. You can tighten those settings. A run never loosens them.

## Built-in starters

**Poetry Assistant.** Intent, Form, Stanza Map, Arc Shaping, Polish. A personal poem, with a meter strip and a Story Map.

**Meeting notes to action items.** Gather, Sort, Owners, Recap. Paste notes or talk through a meeting. Owners stay blank when the notes never named one.

**Learn a topic step by step.** Aim, Map, Practice, Check. A few sittings, taught from the conversation, with no web.

**Careful code review.** Scope, Read, Findings, Report. Choose a folder. The run may list, search, and read files there. It cannot edit, run a shell, or leave this Mac.

**Letter or email drafter.** Purpose, Shape, Draft, Read-through. A letter or reply in your voice, kept on this Mac.

Each starter uses the guide fields, two or three ways to begin, and an approval gate only on the last stage, when the work is ready to keep.

## Poetry Assistant

Five stages: Intent, Form, Stanza Map, Arc Shaping, Polish.

Ways to begin: **Start from an idea**, **Bring a poem I wrote**, **Pick a form first**.

Every syllable count, stress pattern, meter check, and rhyme check runs in `prosody.rs`. The dictionary is the CMU Pronouncing Dictionary, gzipped in the binary, with a vowel-cluster fallback for names. The model is told to call `analyze_meter` and never to count.

Common meter is alternating longer and shorter lines. The checker lines the scan up with that pattern, so a short line scanned on its own, a pair that starts on the short line, or a stanza sent as one string still maps correctly. A line that matches the length stays On unless it opens on a turned foot, which is Close. An extra light beat at the end is Close. A rhyme miss is reported as rhyme, not as lines that left the pattern.

The Form stage locks with `set_poem_form`. A scan saves the draft on the work surface even before the stanza map exists. A recipe turn may scan at most twice. If the same tool keeps repeating, the turn stops, the best draft stays on the work surface, and the chat says you can keep it, ask for a rewrite, or change the form. Consecutive calls of the same tool show as one quiet line, such as “Checking the rhythm…”, which you can open for the steps.

The Poetry Studio work surface shows:

- the draft with a meter strip of beats per line (a filled pip is a stressed beat), including a scan saved before the stanza map exists
- a status mark for each line: a circle labeled On, a diamond labeled Close, or a triangle labeled Off, plus a plain hint such as "This line runs short for the form"
- a Story Map: movements, a thread grid, and a stanza list
- approval cards for arc edits, with restore from a revision
- export as Messages text or a 5×7 printable card

Counts stay off the page. The strip is the check.

Arc edits wait on the approval cards. Typing approval in the chat does not apply them. If the model calls `apply_edit` while cards are still waiting, the tool returns an error that tells it to use the cards, and the stanza map stays as it was. Approve or Reject on the card still applies the edit.

If a chat is opened after a tool step stopped before its result was saved, Outrein marks that step `This step didn't finish. Retry?` and shows the thread. A meter report the strip cannot draw is left off the card, so the window stays up. Preview of that recovered state: `?preview=1#poetry-recovered`. Preview of a stopped meter loop, with the draft on the work surface: `?preview=1#poetry-loop`.

Preview routes for the guided start:

- Gallery: `?preview=1#recipes`
- Gallery with hidden built-ins: `?preview=1#recipes-hidden`
- Delete a run: `?preview=1#recipe-run-delete`
- Delete a recipe: `?preview=1#recipe-delete`
- New recipe builder: `?preview=1#recipe-builder`
- Builder with a filled recipe: `?preview=1#recipe-builder-filled`
- Builder with an inline problem: `?preview=1#recipe-builder-invalid`
- Export menu: `?preview=1#recipe-export-menu`
- Import preview: `?preview=1#recipe-import-preview`
- Import collision: `?preview=1#recipe-import-collision`
- Shared gallery: `?preview=1#recipe-shared`
- Shared recipe import: `?preview=1#recipe-shared-import`
- Share to gallery: `?preview=1#recipe-share-sheet`
- Poetry overview: `?preview=1#recipe-overview`
- Meeting notes overview: `?preview=1#recipe-overview-notes`
- Duplicate copy: `?preview=1#recipe-duplicate`
- Starter form: `?preview=1#recipe-starter`
- Intent stage: `?preview=1#poetry-intent`
- Waiting approval: `?preview=1#poetry-approval`
- Resumed run: `?preview=1#poetry-resume`
- Learn a topic run: `?preview=1#learn-run`
- Learn a topic run with the Files pane: `?preview=1&files=1#learn-run`
- Meeting notes run: `?preview=1#meeting-run`
- Code review run: `?preview=1#review-run`
- Letter drafter run: `?preview=1#letter-run`

![Recipes gallery, light](screenshots/recipes/gallery-light.png)
![Recipes gallery, dark](screenshots/recipes/gallery-dark.png)
![Show hidden recipes, light](screenshots/recipes/hidden-light.png)
![Show hidden recipes, dark](screenshots/recipes/hidden-dark.png)
![Delete a recipe run, light](screenshots/recipes/run-delete-light.png)
![Delete a recipe run, dark](screenshots/recipes/run-delete-dark.png)
![Delete a recipe, light](screenshots/recipes/recipe-delete-light.png)
![Delete a recipe, dark](screenshots/recipes/recipe-delete-dark.png)
![New recipe builder, light](screenshots/recipes/builder-empty-light.png)
![New recipe builder, dark](screenshots/recipes/builder-empty-dark.png)
![Recipe builder with live preview, light](screenshots/recipes/builder-filled-light.png)
![Recipe builder with live preview, dark](screenshots/recipes/builder-filled-dark.png)
![Recipe builder inline validation, light](screenshots/recipes/builder-invalid-light.png)
![Recipe builder inline validation, dark](screenshots/recipes/builder-invalid-dark.png)
![Export recipe menu, light](screenshots/recipes/export-menu-light.png)
![Export recipe menu, dark](screenshots/recipes/export-menu-dark.png)
![Import recipe preview, light](screenshots/recipes/import-preview-light.png)
![Import recipe preview, dark](screenshots/recipes/import-preview-dark.png)
![Import recipe collision, light](screenshots/recipes/import-collision-light.png)
![Import recipe collision, dark](screenshots/recipes/import-collision-dark.png)
![Shared recipes, light](screenshots/recipes/shared-light.png)
![Shared recipes, dark](screenshots/recipes/shared-dark.png)
![Shared recipe import, light](screenshots/recipes/shared-import-light.png)
![Shared recipe import, dark](screenshots/recipes/shared-import-dark.png)
![Share to gallery, light](screenshots/recipes/share-sheet-light.png)
![Share to gallery, dark](screenshots/recipes/share-sheet-dark.png)
![Poetry overview, light](screenshots/recipes/overview-light.png)
![Poetry overview, dark](screenshots/recipes/overview-dark.png)
![Meeting notes overview, light](screenshots/recipes/overview-notes-light.png)
![Meeting notes overview, dark](screenshots/recipes/overview-notes-dark.png)
![Duplicate copy, light](screenshots/recipes/duplicate-light.png)
![Duplicate copy, dark](screenshots/recipes/duplicate-dark.png)
![Starter form, light](screenshots/recipes/starter-light.png)
![Starter form, dark](screenshots/recipes/starter-dark.png)
![Intent stage, light](screenshots/recipes/intent-light.png)
![Intent stage, dark](screenshots/recipes/intent-dark.png)
![Waiting approval, light](screenshots/recipes/approval-light.png)
![Waiting approval, dark](screenshots/recipes/approval-dark.png)
![Resumed run, light](screenshots/recipes/resume-light.png)
![Resumed run, dark](screenshots/recipes/resume-dark.png)
![Poetry run with the meter strip, light](screenshots/recipes/poetry-run-light.png)
![Poetry run with the meter strip, dark](screenshots/recipes/poetry-run-dark.png)
![Story Map, light](screenshots/recipes/story-map-light.png)
![Story Map, dark](screenshots/recipes/story-map-dark.png)
![Recovered poetry thread, light](screenshots/recipes/poetry-recovered-light.png)
![Recovered poetry thread, dark](screenshots/recipes/poetry-recovered-dark.png)
![Stopped meter loop, light](screenshots/recipes/poetry-loop-light.png)
![Stopped meter loop, dark](screenshots/recipes/poetry-loop-dark.png)
![Learn a topic run, light](screenshots/recipes/learn-run-light.png)
![Learn a topic run, dark](screenshots/recipes/learn-run-dark.png)

## Where to open it

Recipes is under Library in the sidebar and in ⌘K. Open a card for the overview, then **Begin**. Runs in progress show **Resume**. Recipe chats appear in Recents with the recipe name and the current stage.

## License notice for the dictionary

The Carnegie Mellon Pronouncing Dictionary is redistributed under the notice in `src-tauri/prosody/CMUDICT-LICENSE.txt`. See also `NOTICE`.
