# Recipes

Recipes turn Outrein into a set of guided, local workflows. A recipe is a folder of JSON and Markdown: a manifest, a system prompt, and stage skills. It never carries executable code. The same trust rule as probe packs and plugins applies: text is read, nothing from the folder is run.

Phase 1 ships the framework core and the first starter, **Poetry Assistant**.

## What a recipe bundles

- `recipe.json`: id, version, privacy, parameters, tool allow-list, and ordered stages with typed artifacts.
- `prompts/system.md`: the assistant's standing instructions.
- `skills/*/SKILL.md`: one skill per stage, loaded into the prompt for the active stage only.

Built-in starters live in `src-tauri/recipes/`. User recipes can sit in `<data dir>/recipes/<id>/`. A project can override with `.outrein/recipes/<id>/`. Later sources replace the same id.

## Validate, Preview, Full Run

**Validate** checks the manifest with no model call: schema, stage order, skill files, known tools, and privacy. Recipes that set `localOnly` cannot allow web or shell.

**Preview** opens a short run. Poetry Assistant seeds two sample stanzas and scans them with the meter tools, so you can see the strip before a long draft.

**Full Run** creates a chat, binds the recipe's tools, and saves each stage's artifact in SQLite (`recipe_runs`, `recipe_stage_artifacts`, `recipe_revisions`). You can pause, quit, and resume. Stages with an approval gate wait.

## Privacy

A recipe can keep the chat local, refuse web and shell, and leave Sleep and global memory out. You can tighten those settings. A run never loosens them.

## Poetry Assistant

Five stages: Intent, Form, Stanza Map, Arc Shaping, Polish.

Every syllable count, stress pattern, meter check, and rhyme check runs in `prosody.rs`. The dictionary is the CMU Pronouncing Dictionary, gzipped in the binary, with a vowel-cluster fallback for names. The model is told to call `analyze_meter` and never to count.

The Poetry Studio side pane shows:

- a stage stepper
- the draft with a meter strip of beats per line (a filled pip is a stressed beat)
- a status mark for each line: a circle labeled On, a diamond labeled Close, or a triangle labeled Off, plus a plain hint such as "This line runs short for the form"
- a Story Map: movements, a thread grid, and a stanza list
- approval cards for arc edits, with restore from a revision
- export as Messages text or a 5×7 printable card

Counts stay off the page. The strip is the check.

Arc edits wait on the approval cards. Typing approval in the chat does not apply them. If the model calls `apply_edit` while cards are still waiting, the tool returns an error that tells it to use the cards, and the stanza map stays as it was. Approve or Reject on the card still applies the edit.

If a chat is opened after a tool step stopped before its result was saved, Outrein marks that step `This step didn't finish. Retry?` and shows the thread. A meter report the strip cannot draw is left off the card, so the window stays up. Preview of that recovered state: `?preview=1#poetry-recovered`.

![Recipes gallery, light](screenshots/recipes/gallery-light.png)
![Recipes gallery, dark](screenshots/recipes/gallery-dark.png)
![Poetry run with the meter strip, light](screenshots/recipes/poetry-run-light.png)
![Poetry run with the meter strip, dark](screenshots/recipes/poetry-run-dark.png)
![Story Map, light](screenshots/recipes/story-map-light.png)
![Story Map, dark](screenshots/recipes/story-map-dark.png)
![Recovered poetry thread, light](screenshots/recipes/poetry-recovered-light.png)
![Recovered poetry thread, dark](screenshots/recipes/poetry-recovered-dark.png)

## Where to open it

Recipes is in the sidebar and in ⌘K. **Run** starts a full chat. **Preview** starts the sample. **Runs** lists that recipe's executions.

## License notice for the dictionary

The Carnegie Mellon Pronouncing Dictionary is redistributed under the notice in `src-tauri/prosody/CMUDICT-LICENSE.txt`. See also `NOTICE`.
