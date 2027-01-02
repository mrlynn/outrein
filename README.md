
<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/outrein/readme-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="brand/outrein/readme-light.png" />
    <img src="brand/outrein/readme-light.png" alt="Outrein, with Pip, an etched round bird on a perch" width="500" />
  </picture>
</h1>

[![Latest release](.github/assets/readme-badge.svg)](https://github.com/mrlynn/outrein/releases/latest)
[![macOS 13+](https://img.shields.io/badge/macOS-13%2B-555)](#install)
[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE)

A native Mac app for learning how an agent harness and a local model behave together. Point it at Ollama, OMLX, LM Studio, MLX, or any OpenAI-compatible server such as llama.cpp or vLLM. The probes, the cards, and the leaderboard stay on this machine. Nothing from those tools is uploaded.

The marketing site is [outrein.com](https://outrein.com). Its source is in [`site/`](site/README.md).

Built with [Tauri 2](https://tauri.app), React + TypeScript + Material UI, a Rust core, and SQLite.

## Install

```sh
brew install --cask mrlynn/outrein/outrein
```

Or **[download Outrein.dmg](https://github.com/mrlynn/outrein/releases/latest/download/Outrein.dmg)** (macOS 13 or later, Apple Silicon and Intel), open it, and drag Outrein to Applications. Every version is on the [Releases](https://github.com/mrlynn/outrein/releases) page.

The Homebrew tap is [mrlynn/homebrew-outrein](https://github.com/mrlynn/homebrew-outrein). Seed files, the CI token, and the disk image are in [docs/install.md](docs/install.md). Releases are signed with a Developer ID and notarized by Apple, so macOS opens Outrein without a Gatekeeper warning.

Outrein carries its own engine (llama.cpp) for GGUF models; see [docs/built-in-engine.md](docs/built-in-engine.md). It also works with a local model server such as [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai) or MLX.

After the first updater-enabled release, Outrein can check for later versions and offer **Restart to Update**. See [docs/updater.md](docs/updater.md).

To run `outrein` in Terminal after a disk-image install, choose **Outrein › Install Command Line Tool…**. The Homebrew cask already links the command. See [docs/headless.md](docs/headless.md).

What changed in each version is in [CHANGELOG.md](CHANGELOG.md).

## First run

The first time Outrein opens, it looks at this Mac and offers one model that fits, with a plain reason. If a model server is already running, **Use what you already have** is the other first choice. Two screens, then a chat with a few starters. Listen, the command line tool, and dreaming wait on Home under **Set up later**.

![First run, light](docs/screenshots/first-run/welcome-empty-light.png)
![First run, dark](docs/screenshots/first-run/welcome-empty-dark.png)
![Set up later, light](docs/screenshots/first-run/welcome-setup-light.png)
![Set up later, dark](docs/screenshots/first-run/welcome-setup-dark.png)

Details: [docs/first-run.md](docs/first-run.md).

## Import from ChatGPT or Claude

Coming from ChatGPT or Claude? Export your data there, then choose **File › Import from ChatGPT or Claude…**. Drop the zip, check the preview, and import. Titles, times and the chats you last saw come across. Claude projects become Outrein projects. The same export can be imported again without making copies. Dreaming leaves imported chats alone unless you ask it to learn from them. Everything stays on this Mac. `outrein import PATH` does the same from Terminal.

![Import, light](docs/screenshots/import/import-light.png)
![Import, dark](docs/screenshots/import/import-dark.png)
![Import preview, light](docs/screenshots/import/import-preview-light.png)
![Import preview, dark](docs/screenshots/import/import-preview-dark.png)

See [docs/import.md](docs/import.md) and [docs/switching.md](docs/switching.md).

## Terminal preview

Run `outrein tui --model ollama::YOUR_MODEL` for streaming chat, tool approvals and staged-diff review in a terminal. See the [terminal guide](docs/tui.md) for development builds, session resume and current limitations.

## What you can learn

**Models.** Search GGUF models on Hugging Face, each sized against the memory this Mac has for models, with a picker for every version and a Download into the built-in engine. On this Mac lists what your model servers offer and what Ollama, LM Studio, oMLX and others already left on disk. Every model has a plain-language page: architecture, parameter count, context length, quantization, the chat template, tool calling, and benchmarks copied from the model card with the source named, plus its fingerprint and its family. If a pull fails, the message says what to try next, and Ollama’s own words stay under Details.

**Fingerprint.** A radar of how a model behaved on this machine: instruction following, JSON, tool calling, reasoning, code, long-context recall, refusal, verbosity, and speed. Each axis is the mean of your own probe scores and, for long context, the recall map. One sample is drawn dashed. An axis with no samples is left empty. Hover or focus an axis to see which probes and runs produced it, how many samples, and the date. **Fingerprint this model** runs only the probes still missing. The same chart overlays two to four models in Compare, in each model’s color, and it is saved on an experiment card when a run measured any axis.

**Family.** A lineage of base models, fine-tunes, quantizations, merges, and adapters. Links come from the cached Hugging Face card (`base_model`, `base_model_relation`, and `base_model:` tags) and from Ollama (`parent_model`, quantization, and the Modelfile `FROM` line). A solid edge was named by that source. A dashed edge is inferred, and the table says so. Installed models are highlighted. The Family tab is the whole library; a model’s page shows its own branch. The graph is cached in SQLite. If Hugging Face does not answer, the saved copy and the models installed here still draw.

**Compare.** Two to four models, a spec table of what differs, the fingerprint overlay when you have local scores, and the same prompt streaming in each column. Token lens can mark the first token where two replies diverge.

**Test.** A curated probe suite (tool calling, instruction following, reasoning, coding with a Python check, needle-in-a-haystack, structured output, refusal, verbosity, latency, tokens per second). The scorecard shows the raw reply and the harness trace. Bake-off runs one task on isolated copies of a workspace. The Lab tab is a harness A/B test: one model, two variants that differ in one dial, repeated N times, with the mean, the spread, and whether the gap is within that noise. **Before and after** in the same Lab runs each model twice, once with the adaptive harness off and once with today's defaults, and says in a plain sentence whether Adaptive helped, hurt, or made no clear difference. Recall plants one fact at several depths and lengths and draws whether the model still has it.

**This machine.** A leaderboard of your own probe and lab runs: model, quantization, tokens per second, time to first token (load time plus prompt evaluation), VRAM from Ollama, probe score, and when you last ran it. An optional column shows watt-hours per passed probe. It is an estimate unless powermetrics could sample this Mac without administrator rights. A pass with no timing is left unknown. Filter to models that fit and score above a line you choose.

**Cost.** A run, a probe suite, a bake-off, a lab experiment, and a saved card can show what the local work cost: watt-hours from the recorded duration and a wattage, electricity at a $/kWh you set, and the same token counts at public list prices. The wattage is yours, a short powermetrics sample when that tool runs without administrator rights, or a per-chip default you can edit. Prices live in a local JSON table with an as-of date and a source URL. The app does not fetch them. Every figure is labeled estimate or measured, and the assumptions are one click away.

**Guess.** Before a probe run, optionally pick the model you think will pass each probe. The scorecard marks the guesses and keeps a running intuition score. On a token-lens reply you can guess the next word, then reveal the model’s top choices.

**Cards.** Save a probe scorecard, a bake-off, a lab result, or a before-and-after comparison as a card: the question, the dials, the verdict, a small chart, the fingerprint when the run measured one, and the facts needed to run it again (model digest and quantization, harness variant, probe pack and version, Ollama version, chip, memory, and OS). Export JSON or a PNG. Open a card someone else exported and re-run it here. The comparison says **similar** or **different**. The same settings can still diverge across hardware, even at temperature 0 with a fixed seed, so a match is not called identical. Older results that were saved before these facts existed show unknown.

**Packs.** The built-in suite ships as a pack. You can add another pack from a folder or a Git URL: a manifest with a name, version, author, categories, and a line about what each probe teaches. Packs are JSON and TOML only. The app never runs code from an imported pack, and it asks before it copies one. A probe that checks code uses the app’s own Python checker, inside the sandbox it already uses. Packs can be enabled, disabled, updated, or removed.

**Runs.** A debugger for a chat, a comparison, a probe, a bake-off, a fork, or a lab trial. The window is a run list, a readable timeline, and a large pane for the selected step. A chat lists every saved turn, and opening one loads that turn alone. Model replies are drawn as text. System prompt, tool schemas, and messages fold away until you open them. Tool calls and results are pretty-printed JSON, with a copy button. Each model step keeps the exact request. A context meter says how full the window was, in words. Approval cards record Allow, Always allow, Deny, or Stop, and how long the card waited. Tool results keep how long the tool ran. Fork re-runs from a step you edit. Failures collect the repairs across runs. Export JSON saves the open trace. Preview: `?preview=1#runs-read`.

![Runs inspector, light](docs/screenshots/runs/runs-read-light.png)
![Runs inspector, dark](docs/screenshots/runs/runs-read-dark.png)

**Lessons.** Short readings that open the screens already in the app: temperature in the lab, token confidence, quantization against the leaderboard, context and lost-in-the-middle on the recall map, tool calling in the runs debugger, and fingerprinting a model. Each lesson is a JSON file with a try step and one check question. The built-in pack ships with the app. Progress stays in SQLite. Lessons is in the command palette. Turn on **Settings › General › Show Lab and learning** to put Lessons under Model Lab, inside Library. A try step still opens when no model is installed.

**Chat.** The same harness as a workbench: tools, approvals, profiles, MCP servers, and side-by-side replies. No cloud model is required. Switching chats, opening New chat, and moving between Library pages stay on the window without waiting for those reads.

**Roost.** **Roost** in the sidebar is the home for work: what needs you, with the longest wait on top, and what each project and assistant did today. Assistants are marked with a round token: Grok Bot's official logo where the brand rules allow it, and letters for the others. Those logos belong to their owners and do not mean they endorse Outrein. See [docs/third-party-logos.md](docs/third-party-logos.md). Its **Board** shows the same work on cards that move by themselves, from Ideas to Done, starting with your open GitHub issues and the cards you write yourself. **Table** lists those cards as rows that you can sort. From there you can start Claude Code or Codex on a card, in a separate copy of the project. It can show your Claude Code and Codex sessions and your pull requests on GitHub too, once you turn that on under **Connections**, which also has instructions to paste to any other assistant so that it joins. A notification tells you when one of them begins to wait for you, and Pip answers "What needs me?" in any chat. **All activity** there lists everything, including after a restart. Long work keeps going when you switch chats or screens. **Running now** (the line at the bottom of the sidebar, or ⇧⌘A) is a compact live list; **See all in Roost** opens this screen. Search with ⌘F, filter by kind, and answer Allow, Deny, or Approve in the list. A failed run says why in plain words and offers Retry. Closing the window leaves the work in the menu bar. Quitting asks first if something is still going. See [docs/roost.md](docs/roost.md) and [docs/activity.md](docs/activity.md). Preview: `?preview=1#roost`, `?preview=1#activity`.

**Dictation (early version).** Turn it on in **Settings › General**, press the microphone in the message box or ⇧⌘D, and say what you want. Pip writes it there for you to read, change and send. The sound stays on this Mac and isn't kept. See [docs/dictation.md](docs/dictation.md). Preview: `?preview=1#dictation`.

**Read aloud.** Pip reads any reply to you with a natural voice that runs on your Mac, and can answer aloud when you ask by voice. See [docs/read-aloud.md](docs/read-aloud.md). Preview: `?preview=1#read-aloud`.

**Talk with Pip.** A hands-free conversation on a screen of its own. Small talk is answered on a fast voice model; real work goes to the chat model, and you can keep talking while it runs. While Pip talks, start speaking to cut in. Room sounds lower his voice first; he stops only for real speech, and the conversation carries on. See [docs/talk.md](docs/talk.md). Preview: `?preview=1#talk-listening`.

**Meetings.** **Meetings** under **Library** lists every call Pip has listened to. When a call ends, Pip writes its notes: what was decided, who does what and what is still open, each with a link to the moment it was said. Your own follow-ups are at the top, to tick off. Search the notes and everything that was said and open the call at that moment, or narrow the list by person, project or time. See [docs/meetings.md](docs/meetings.md). Preview: `?preview=1#meetings`.

![Roost, light](docs/screenshots/roost/roost-light.webp)
![Roost, dark](docs/screenshots/roost/roost-dark.webp)
![Roost board, light](docs/screenshots/roost/board-light.webp)
![Roost board, dark](docs/screenshots/roost/board-dark.webp)
![A card with the results of testing and reviewing](docs/screenshots/roost/proof-light.webp)
![A card you wrote yourself](docs/screenshots/roost/own-light.webp)
![What you see before Claude Code starts](docs/screenshots/roost/start-light.webp)
![Activity, light](docs/screenshots/activity/activity-light.png)
![Activity, dark](docs/screenshots/activity/activity-dark.png)
![Running now, with See all in Activity, light](docs/screenshots/running-now-activity-light.png)
![Running now, with See all in Activity, dark](docs/screenshots/running-now-activity-dark.png)
![A failed item, light](docs/screenshots/activity/activity-failed-light.png)
![A failed item, dark](docs/screenshots/activity/activity-failed-dark.png)
![Quit confirm, light](docs/screenshots/activity/activity-quit-light.png)
![Quit confirm, dark](docs/screenshots/activity/activity-quit-dark.png)

**Memory and context.** Each answer can show a quiet chip for how full the window was, such as `6.2k of 8k`. Open it to see what the model saw beside the answer: system and standing instructions, the recipe, memories, project context, mentions, files, earlier messages, tool results, and anything left out, with token counts. Esc closes that panel. **Memory** under **Library** in the sidebar lists every saved fact so you can search with ⌘F, edit, pin, forget, and scope it to Everywhere or one project. The **Dreams** tab holds the Dream Journal: nights of sleep, Morning review, and the Ratchet logbook. See [docs/memory-and-context.md](docs/memory-and-context.md).

![Context chip, light](docs/screenshots/context-chip-light.png)
![Context chip, dark](docs/screenshots/context-chip-dark.png)
![What the model saw, light](docs/screenshots/context-inspector-light.png)
![What the model saw, dark](docs/screenshots/context-inspector-dark.png)
![Memory, light](docs/screenshots/memory-view-light.png)
![Memory, dark](docs/screenshots/memory-view-dark.png)
![Memory scope, light](docs/screenshots/memory-scope-light.png)
![Memory scope, dark](docs/screenshots/memory-scope-dark.png)
![Memory Dreams, light](docs/screenshots/memory-dreams-light.png)
![Memory Dreams, dark](docs/screenshots/memory-dreams-dark.png)

**Recipes.** Guided local projects. A recipe is JSON and Markdown: stages, skills, a tool allow-list, privacy defaults, and optional guide fields (summary, duration, starters, what each stage needs). It never carries code. Built-in starters ship with the app and stay read-only: **Poetry Assistant**, **Meeting notes to action items**, **Learn a topic step by step**, **Careful code review**, and **Letter or email drafter**. **New recipe** opens a builder that writes the same folder, with a live preview of the card and overview. Duplicate any recipe to make a copy you can edit. **Export recipe…** writes one `.outrein-recipe` file. **Import recipe…** shows a preview, then adds it. If that id is already here, Replace or Keep both. Built-in ids are never overwritten. **Recipes › Shared** lists recipes from the gallery on GitHub, fetched only when you open that tab. **Share to gallery…** exports a file and explains how to submit it. See [docs/recipes.md](docs/recipes.md) and [gallery/README.md](gallery/README.md). Recipes opens a gallery; a card opens an overview, not a chat. A run keeps a stage stepper in the header. The Now card sits with the conversation. Recipes without a work surface keep the chat centered; Poetry Studio splits the window beside the chat. You can delete a run from the gallery or the run header; the conversation and stage progress go, and files it wrote stay unless you also move them to the Trash. A copy you own moves to the Trash when you delete it. Built-in starters can be hidden, then shown again. Poetry Assistant still checks meter in Rust from the CMU Pronouncing Dictionary. Common meter accepts a clean 8/6 pair, including a short line scanned on its own. A recipe turn scans at most twice, then keeps the best draft on the Poetry Studio work surface. Repeated tool steps fold into one quiet line such as “Checking the rhythm…”. See [docs/recipes.md](docs/recipes.md).

![Recipes gallery, light](docs/screenshots/recipes/gallery-light.png)
![Recipes gallery, dark](docs/screenshots/recipes/gallery-dark.png)
![New recipe builder, light](docs/screenshots/recipes/builder-filled-light.png)
![New recipe builder, dark](docs/screenshots/recipes/builder-filled-dark.png)
![Import recipe preview, light](docs/screenshots/recipes/import-preview-light.png)
![Import recipe preview, dark](docs/screenshots/recipes/import-preview-dark.png)
![Shared recipes, light](docs/screenshots/recipes/shared-light.png)
![Shared recipes, dark](docs/screenshots/recipes/shared-dark.png)
![Poetry Assistant overview, light](docs/screenshots/recipes/overview-light.png)
![Poetry Assistant overview, dark](docs/screenshots/recipes/overview-dark.png)
![Poetry Assistant at the Intent stage, light](docs/screenshots/recipes/intent-light.png)
![Poetry Assistant at the Intent stage, dark](docs/screenshots/recipes/intent-dark.png)
![Poetry Assistant after a stopped meter loop, light](docs/screenshots/recipes/poetry-loop-light.png)
![Poetry Assistant after a stopped meter loop, dark](docs/screenshots/recipes/poetry-loop-dark.png)

## Design

The app uses one shared visual system: spacing, type, radii, color, and motion tokens, plus page, split, card, and empty-state pieces. See [docs/design/system.md](docs/design/system.md) and the screen audit in [docs/design/audit.md](docs/design/audit.md).

**Pip.** Illustrated Pip, at 40px and larger, has living eyes: it blinks, looks toward the pointer, and breathes very slightly. From 64px the idle drawing is cut into a head, wing, tail, body and perch, so the head can turn a little toward the gaze, the body can breathe on its own, a wing can ruffle now and then at idle, and the tail can flick when a run finishes. Between 40px and 64px the single drawing keeps the living eyes. The same eyes take on the mood of the moment — listening while you type, thinking after you send, working while a reply streams, a short happy squint or wide-eyed startle, and a curious lean when the pointer rests nearby. Assistant birds keep the same living eyes from 40px up, printed in each look’s ink; only the assistant running the chat takes those moods, and the others stay idle. Pixel, Still and Hidden stay as they are. The living eyes and layers rest with Reduce Motion, Low Power Mode, and when the window is hidden. Preview: `?preview=1#pip-rig`.

The marketing site uses that same layered Pip in the hero, and `python3 scripts/art/feathers.py` cuts Pip's engraved feather sheet for the field-guide plate. See [`site/README.md`](site/README.md).

Screenshots of the app show the default sidebar, with Lab off and Library folded. Lab screens such as Runs turn Lab on, and Library opens so Model Lab is visible inside it.

Home offers **Listen to a call**, and **Review changes** when a thread is waiting. **Compare models** is on Home when **Settings › General › Show Lab and learning** is on.

![Home, light](docs/screenshots/design/home-light.png)
![Home, dark](docs/screenshots/design/home-dark.png)
![Runs, dark](docs/screenshots/design/runs-read-dark.png)

## Status

**The original four product steps and local-model phases 1–5 are built** (signing is ready but off until there's a Developer ID).

- **One model picker across servers**: Ollama, OMLX, LM Studio and MLX (`mlx_lm.server`) presets, plus any OpenAI-compatible server you add (llama.cpp, vLLM, …). In Settings → Models, enable OMLX, enter its URL (default `http://localhost:8000/v1`) and API key, test the connection, then save. Testing does not save or enable a server. OMLX discovery excludes known audio-only, embedding and reranking models and uses advertised context limits. Missing capability metadata remains unknown. Existing servers and credentials are preserved; the new OMLX preset starts disabled. Servers that aren't running are reported and skipped
- Streaming chat with markdown rendering and a Stop button; conversations saved to SQLite
- **Agent mode** (the Tools switch): the model can call tools in a loop until it has an answer
  - A turn that gets stuck (repeats itself, goes in circles, or keeps failing the same way) is warned, then stopped with a summary and clear next steps: a hint, a stronger model, smaller steps, or keep the answer. See [docs/adaptive-harness/guard.md](docs/adaptive-harness/guard.md)

    ![A stuck turn, stopped with ways to go on](docs/screenshots/adaptive-harness/stuck-light.png)
  - Settings tuned to each model from how it did on your Mac: how it calls tools, how long its instructions are, when long chats are summarized, which tools it sees, and its temperature. Each has a plain reason, and anything you set yourself stays yours. See [docs/adaptive-harness/tuning.md](docs/adaptive-harness/tuning.md)

    ![The settings tuned for a model, with why](docs/screenshots/adaptive-harness/tuned-light.png)
  - A model that tends to miss parts of a request looks over its answer once before finishing, and fixes clear mistakes. The first draft stays in Runs. See [docs/adaptive-harness/self-check.md](docs/adaptive-harness/self-check.md)

    ![An answer the self-check corrected, with the note that says so](docs/screenshots/adaptive-harness/self-check-light.png)
  - On **Auto**, Pip picks the model for each chat from the ones on your Mac, weighing the wait to load one against how likely a good answer is, and says why. New chats start on it once you have two or more. A server on another computer is left alone unless you allow it, and cloud models always are. See [docs/auto.md](docs/auto.md)

    ![Auto picking a model, light](docs/screenshots/auto-light.png)
    ![Auto picking a model, dark](docs/screenshots/auto-dark.png)
  - When a turn gets stuck, or needs something the model measured as weak at, the chat can offer to continue with a bigger model you have that fits in memory. Nothing switches without a yes, and Runs records it. See [docs/adaptive-harness/handoff.md](docs/adaptive-harness/handoff.md)

    ![A card offering to continue with a bigger installed model](docs/screenshots/adaptive-harness/handoff-light.png)
  - When the same failure keeps coming back, or Lab shows one setting beat another, the model's settings list suggests a change with its evidence. Nothing changes until you accept it. See [docs/adaptive-harness/learning.md](docs/adaptive-harness/learning.md)

    ![Two suggestions with their evidence, above the settings tuned for a model](docs/screenshots/adaptive-harness/suggestions-light.png)
  - To see whether a model can do your kind of work, run a job kit: 12 real jobs with automatic checks, for engineering, writing, knowledge work, science or video. `outrein kits run -m qwen4:latest -k writing`. See [docs/kits.md](docs/kits.md)
  - To see whether that harness helps a model on this Mac, run `outrein prove` or open Lab › Before and after. See [docs/adaptive-harness/proof.md](docs/adaptive-harness/proof.md)

    ![Before and after setup, light](docs/screenshots/prove/prove-setup-light.png)
    ![Before and after sample verdicts, dark](docs/screenshots/prove/prove-score-dark.png)
  - `list_dir`, `glob`, `grep`, `search_code`, and `read_file` (with line `offset` / `limit`) confined to the chat's workspace folder (no `..` or symlink escapes). Listings and searches skip `.git` and paths matched by `.gitignore`. `search_code` embeds a query with Ollama and returns the closest indexed snippets
  - `search_replace` for an exact, unique snippet, and `write_file` to create or replace a whole file
  - `run_shell` in the workspace (login shell, 60s timeout). On macOS it is wrapped in Seatbelt by default, so it can write only inside the workspace, `/tmp`, and `/dev/null`
  - `fetch_url` for web pages and text
- Context window, temperature, thinking, top_p, top_k, seed, and num_predict are stored per model (like the tool-calling mode). The sampling chip’s advanced fields edit the last four; empty means the model server’s default. The prompt is estimated, older tool output is compacted to fit, and the toolbar shows tokens used / window. The model pill also draws a thin fill of `prompt_eval_count` against `num_ctx`, and says Truncated when Ollama filled the window and dropped the front of the prompt. Ollama is sent those `options` when they are set. OpenAI-compatible servers are sent `max_tokens` (`num_predict` when it is set) and top_p, top_k, and seed when they are set
- **Token lens**: each reply can be read token by token. A faint token was nearly certain. A heavy underline is where the model hesitated, which is usually where it goes wrong. Click or focus a token to see the alternatives the server considered, with a bar and a percent for each. The strip also shows mean confidence, the lowest-confidence spans, and a perplexity estimate. Compare marks the first token where two replies to the same prompt diverge, and each model’s confidence there. Settings → Token lens is on by default. The request sends `logprobs: true` and `top_logprobs: 5` (Ollama since 0.12.11, and OpenAI-compatible servers that support the same fields). A server that rejects the fields is retried once without them. A reply saved without probabilities says so, instead of pretending the model was certain. Only the first 512 tokens are stored, each with its top five alternatives. Picking an alternative and continuing from that token is not offered: `/api/chat` does not resume a partial assistant prefix, and `/api/generate` would drop the chat template, so the continuation would not be the same distribution
- Reasoning inside `<think>` blocks is folded in the transcript and left out of the next request
- `AGENTS.md` or `OUTREIN.md` in the workspace is added to the system prompt
- A capped repository map (directory tree and top-level signatures, skipping `.gitignore`, binaries, and lockfiles) is added to the system prompt when a chat has a workspace, so the model can orient before it reads files
- Settings can set a VRAM budget (auto-detected, or a number of GB) and how long Ollama keeps a model loaded (`15m` by default, or until you quit). The model picker shows when an Ollama model is loaded and whether it fits, is tight, or may spill to CPU. Other servers are unchanged when Ollama is not running
- Stop aborts the in-flight model request. A tool call whose JSON does not parse is reported back to the model instead of being run
- **Agent profiles**: save instructions, a default model, tools on/off and an allow-list of tools (including "all tools from this MCP server") as a named profile, then pick it per chat. A profile's tools are the only ones the model sees, and calls to anything else are refused
- **Compare two models side by side**: send one prompt to both, watch them stream, and see tokens/sec, time and tool-call counts for each. Comparisons are saved and grouped in the sidebar, and they use the chat's workspace and profile so both models can work in the same folder
- **Changeset review** (off by default): a profile, or one chat, can stage `write_file` and `search_replace` instead of writing immediately. Later steps in the turn read the proposed files. At the end of the turn you get one review — a file list with +/- counts and each diff — and can apply or reject the changeset, a file, or a hunk. Applying runs the profile's verify command once when one is set. Rejected edits are sent back to the model. Applied edits are checkpointed, so Revert this turn still restores the originals
- **Model bake-off**: pin a prompt, a workspace, and optionally a profile, then run it on two or more local models. Each model gets its own temporary copy of the workspace and they run one after another. Scores (verify, steps, tool calls, diff size, tokens/sec, wall time, errors and tool-JSON repairs) and diffs are saved in SQLite. Applying a winner opens that patch in changeset review against the real workspace
- Every tool call shows as a card with its arguments and result
- Per-tool permissions in Settings: Allow, Ask (approve/deny each call) or Deny. Reads default to Allow; writes, shell and web default to Ask. "Always allow" on an approval card flips a tool to Allow
- Shell command rules in Settings → Tools, such as allow `npm test *` or deny `rm -rf*`. They are checked before the run_shell permission: a deny on any part of a line such as `a && b` wins, and allow needs every part allowed and no `$(...)`. Save one from a shell approval card with "Save a rule for commands like this". Runs shows which rule decided each command
- Lifecycle hooks in Settings → Hooks: shell commands that run at turn start, before a tool call, after a tool call and at turn stop. Each gets the event as JSON on stdin. A hook answers with exit 2 (deny, stderr is the reason) or JSON on stdout such as `{"decision":"ask","reason":"touches prod"}`, `{"arguments":{...}}` to rewrite a call, `{"output":"..."}` or `{"context":"..."}` after a call. For a tool call the order is: profile allow-list, before-tool hooks, shell command rules, then the tool's own setting, and the strictest answer wins. A hook that crashes or times out is ignored. Every hook run is a step in Runs, and the Test button runs a hook once with a sample event
- **Suggested next step** (Settings → Hooks → Built-in, off by default): a turn-stop hook. When a turn ends, a model (the chat's own, or one you pick; a small one keeps the wait short) reads your prompt and the final answer, judges what is still open, and writes the message you would most likely send next. It shows in the empty message field with a "Suggested next step" label: Tab fills it in for you to edit or send, Esc dismisses it, and typing hides it. Nothing is sent on its own. The model's one-line read of the answer is the label's tooltip, and each run is a hook step in Runs. A shell turn-stop hook can do the same by printing `{"suggestion":"…"}`; it gets `prompt`, `answer` and `model` on stdin, and its suggestion takes the place of the built-in one for that turn. Headless runs, bake-offs and goals skip the built-in
- **Subagents** (Settings → Subagents, off by default): the model gets a `delegate` tool and can hand a self-contained task to a subagent. A subagent starts with a clean context, its own short prompt and the brief, never the chat, and only its final report comes back. Each one has a model (the chat model, the profile's fast or heavy model, or any `backend::model` key) and a tool allow-list. Two come built in: a read-only `explorer` on the fast model and a `worker` with every tool on the heavy model. Its tool calls go through the same chain as the main agent's (profile, hooks, command rules, tool setting), and approval cards name the subagent. Its steps are nested under the delegate call in Runs. Subagents cannot delegate further. When the message has images, the main agent can pass them along with `images: true`; a subagent whose model can't see gets a note instead
- **Skills and slash commands** (Settings → Skills): a skill is a folder with a `SKILL.md` (front matter `name` and `description`, then instructions). Skills come from the app's library folder and from the workspace's `.outrein/skills`, `.agents/skills` or `.claude/skills`, where a project skill replaces a library skill with the same name. The system prompt lists only names and descriptions, and the model loads one with the `load_skill` tool when a task matches, so a small window pays one line per skill. Typing `/name` in the composer loads a skill for that message, with the rest of the message as what to apply it to; the load is saved in the chat like a tool call, so later turns keep it. The Lab's Skill dial adds a library skill to the system prompt for one side, to measure whether it helps a model, and the experiment keeps the text it ran with. Install skill packs such as gstack, pstack or Matt Pocock's skills from GitHub with Settings → Skills → Add from GitHub… or `outrein skills add owner/repo`: you see every skill and its notes before installing, nothing in a pack runs, and pack skills start as slash commands only (see [docs/skill-packs.md](docs/skill-packs.md)). Headless runs take `--skills on|off`
- **Project wiki** (project page → Wiki): a per-project Markdown wiki, after Karpathy's LLM wiki, that the model reads before working and keeps up to date with `wiki_read`, `wiki_search` and `wiki_write`. You add sources and ingest them, run a check (lint) pass, and read or edit pages; it lives in the app's data folder. See [docs/wiki.md](docs/wiki.md).
- **Asking Outrein about itself**: a short About Outrein note stays in the prompt, `outrein_help` searches a user guide that ships with this version, and `outrein_status` reports the model, memory, connections and Talk voice in use. Ask what Outrein can do, how to change the voice, what model is on, or whether a feature exists. If the guide does not cover it, the model is told to say it does not know rather than invent a feature. Status answers are names, on or off, and counts, never keys or personal notes. See [docs/help.md](docs/help.md).
- **Web search** (Settings › Servers & Search): a `web_search` tool, off until you pick a provider. SearXNG can run on the same Mac (turn on its json format); the Brave Search API takes a key. Each query leaves the machine, so the tool starts at Ask, and a profile can leave it out. Results are a numbered list of titles, URLs and snippets, and the model reads a page in full with `fetch_url`. Search results change over time, so a run that searched may not repeat exactly; the tool result in Runs keeps what the model saw. Headless runs take `--web-search on|off`.
- **Image generation and editing** (Settings → Images): `image_generate` and `image_edit` tools backed by a local image backend: an OpenAI-compatible `/v1/images/generations` server (such as LocalAI or stable-diffusion.cpp's sd-server; set an edit model and `image_edit` uses its multipart `/v1/images/edits`, as mlx-openai-server offers), Draw Things' HTTP API server, or a ComfyUI workflow exported in API format with `{{prompt}}`, `{{seed}}` and friends as placeholders. Images are saved under `images/` in the workspace (written directly, not staged for review) and shown under the tool call in the chat; Runs keeps a thumbnail on the tool result step. `image_edit` takes a workspace `path`, or edits the latest image in the chat, whether attached or generated. The model gets the tool's text, not the pixels. Both tools start at Ask. Ollama removed its experimental image generation in 0.32.6, so pointing the OpenAI-compatible backend at Ollama fails; the tool and the Check button say so. A setup error tells the agent not to retry. Headless runs take `--image-gen on|off`.
- **Built-in image engine** (Settings → Images → Built-in): makes images on the Mac itself, with no other app. **Set up** installs a private Python with [mflux](https://pypi.org/project/mflux/) (MLX) into the app's own `engine/` folder (uv from its PyPI wheel, then a hash-locked list of 60 packages, about 280 MB to download) and downloads the recommended model for the Mac's memory: FLUX.2 Klein 4B in q3, q4 or q8 (Apache-2.0). Z-Image Turbo and FLUX.2 Klein 9B (non-commercial, needs a license tick) are optional. Models come from `mflux-community` on Hugging Face, pinned to the revision listed when the download starts, checked against their SHA-256, resumable, and refused when the disk is short. A small helper (`engine/server.py`) starts on demand on a random loopback port with a per-launch token, loads the model once, streams steps, and stops after 10 idle minutes (configurable) to free memory; quitting the app stops it, and it exits by itself if the app crashes. Results include the model, seed, steps, load time and peak memory, so runs can be compared. Needs Apple silicon and macOS 14; elsewhere the option explains why. **Remove engine** deletes the one folder. With FLUX.2 Klein (4B or 9B) it also offers `image_edit`: the source (a workspace file or the latest image in the chat) is passed as a reference to mflux's FLUX.2 Klein edit model, the result keeps the source's size and goes to a new file, and the original is never changed. Z-Image Turbo only creates, so with it `image_edit` is not offered.
- **See-and-redo for images** (Settings → Images → Review): after `image_generate` or `image_edit`, a vision model (the chat's own, or one you pick) looks at the result and answers PASS or REDO with concrete prompt fixes. The verdict is appended to the tool result, so even a text-only agent can try again, up to a set number of redos per turn (default 2). An unclear answer counts as PASS, so a confused reviewer never causes a loop. Each verdict is an `image_review` step in Runs. Headless runs take `--image-review on|off`, which is the way to compare with and without review on the same prompts, since Lab probes do not run tools.
- **Plain image edits** (`transform_image`): resize, crop, rotate, flip, convert to PNG, JPEG or WebP, and annotate with boxes, arrows and labels, as a list of steps in one call. It needs no image model, so any model that calls tools can use it, and it works on a workspace file or the latest image in the chat. The result is a new file next to generated images; the source is never changed. On by default; Settings → Images can turn it off to save a small model's context. Done in-process with the `image` crate, so it behaves the same everywhere.
- **Transcript export**: File → Export Chat as Markdown (⇧⌘E), the chat's right-click menu, or Copy Chat as Markdown in the ⌘K palette. The file has the chat's model, workspace and profile, every message with the model (and fast or heavy route) that wrote it, and each tool call with its arguments, diff and result folded in `<details>`, so it reads well on GitHub. Long results are cut at 4,000 characters, and images become a one-line note. Headless: `outrein transcript ID -o chat.md`
- **Git worktrees and commit on apply**: when the workspace is a git repository, the workspace menu shows the branch and offers Work in a New Git Worktree, which moves the chat to a worktree on its own `outrein/<chat>` branch (kept under the app's data folder), so the agent's edits stay off your checkout. Remove Worktree, Keep Its Branch goes back to the main checkout and leaves the branch and its commits. The changeset review gets a Commit to `<branch>` box: applied files, and only those, are committed with the message you give, which starts as the chat's title; your own staged work stays out, and your git config and hooks apply. A failed commit leaves the files written and says why. Headless: `--commit MESSAGE`. Pull requests are left to you
- **Connect apps** (under Library in the sidebar): let the agent read Calendar, Reminders and Contacts on your Mac, and Notion, Linear, Todoist, GitHub, Gmail and Google Drive after you sign in with your browser. Reading is free, every change asks first, and there is no Outrein server. See [docs/connect-apps.md](docs/connect-apps.md)
- **MCP servers** (Settings › Servers & Search): add a local stdio server by command line, a remote Streamable HTTP server (URL, headers, bearer token), or paste the `mcpServers` JSON you already use in Claude Desktop, Cursor or VS Code — including `url` entries. The active workspace is advertised as an MCP root, and recent stderr from stdio servers is shown so a failed server can be debugged. Their tools join the built-in ones as `server__tool`, start on Ask, and get the same approval cards. Uses the official Rust SDK, so it works with both the 2026-07-28 stateless protocol and older servers
- **Tool calling for any model**: per model, choose Native (the API's tool calling), Prompt (tools described in the system prompt, `<tool_call>` blocks parsed from the reply) or Auto, which starts native and switches a model to Prompt the first time it reports no tool support
- Follows macOS light and dark mode
- **Models**: GGUF search on Hugging Face vetted for this Mac (`modelhub.rs`), models already on disk (`localmodels.rs`), and model cards from Ollama (`/api/tags`, `/api/show`) and the Hub ( README, `config.json`, GGUF files, license, downloads). Each model has a plain-language page: architecture, parameter count, context length, quantization, an estimated VRAM fit on this machine, chat template, tool calling, and benchmarks copied from the model card with the source named. Short explainers sit beside the cards. Hub pages are cached in SQLite. A GGUF or Ollama tag can be pulled from the detail page. A repo without a GGUF file explains that and suggests GGUF versions instead of a pull that cannot work
- **Compare**: pick two to four models. A spec table highlights what differs, and the same prompt streams live in each column
- **Test**: probes, bake-off, the harness A/B lab, recall, the hardware leaderboard (with an optional watt-hours column), experiment cards, and probe packs. See [What you can learn](#what-you-can-learn). A model step in a probe trace has the same Tokens toggle as chat. The lab scorecard shows the mean, the spread, and whether the gap is within that noise. A request diff shows the messages, tools, and options that were sent. An override can change more than one dial; the scorecard then says the result is confounded. Recall runs in the background, one cell at a time, and can be cancelled. Every new probe result, bake-off, and lab experiment stores reproducibility metadata. Rows from before that show unknown
- **Runs**: a debugger for a chat, a comparison, a probe, a bake-off, a fork, or a lab trial. The page uses the full window: a run list on the left, a clear header for the open run, a timeline with full step titles, and a large pane for the selected step. A chat lists every saved turn; opening one loads that turn alone. Lanes show setup, model turns, tool calls, results, repairs, and verify. Durations are written in words, such as "under a second" or "about 8 seconds". Tool results keep how long the tool ran. An approval card is a permission step: allowed once, always allowed, denied, or stopped while waiting, with the wait. A transport steps through the run (← → or ↑ ↓, and space to play). Each model step keeps the exact messages, tool schemas, and options that were sent. The reply is drawn as text. System prompt, tool schemas, and messages fold until you open them. Tool calls and results are pretty-printed JSON, with a copy button. A context meter says how full the window was, and flags a prompt the server truncated. The token counts sit under Window details. Fork from a model step edits the system prompt, a message, a tool result, the temperature, top_p, top_k, seed, or num_predict, and re-runs from there on a temporary copy of the workspace, so the real folder changes only when you stage the result for changeset review. A repair opens the raw model text (first bad character marked), what the schema expected, and what the harness sent back. The Failures filter collects those across runs. Export JSON saves the open trace. The Test scorecard shows a repair rate. A cost chip on a run, a probe suite, a bake-off, a lab experiment, and a saved card estimates watt-hours, electricity, and the same token counts at public list prices. The assumptions are one click away, and the figure is labeled estimate or measured. Runs saved before a step kept its full request are marked rebuilt and cannot be replayed exactly
- **Lessons**: a built-in pack of short readings. Each one explains a concept, opens a screen with preset dials, and asks one check question. Progress is stored locally. Lessons is in the command palette. Turn on **Settings › General › Show Lab and learning** to put Lessons under Model Lab, inside Library.

Tool calling works best with models that support it natively, such as Qwen 3, Llama 3.1+, Mistral and GPT-OSS. Models without native tool calling use the prompt-based fallback.

## Using it

The window follows your Mac: light or dark appearance, your accent colour, and a translucent sidebar. By default the sidebar lists New chat, Search, Roost, Library, then Projects, Pinned, Recents and Archived. Library is folded until you open it; inside it are Recipes, Models, Memory and Connect apps. Dreams, the Dream Journal, is a tab on Memory. Roost is the home for work. The connection status and Settings sit at the bottom; the status line always opens Running now, which shows the connection, a Model settings button, and a link to Roost. Turn on **Settings › General › Show Lab and learning** to add a Model Lab group inside Library, with Compare, Test, Runs and Lessons. Runs is eval and experiment history, not live work. Every command is in the menu bar, and these are the ones worth learning:

| Shortcut | Does |
| --- | --- |
| ⌘K | Command palette: actions, models, profiles, lessons, and chats |
| ⌘1 | Models |
| ⌘2 … ⌘4 | Compare, Test (Probes, Bake-off, Lab, Recall, Board, Cards, Packs), Runs, when Lab is on |
| ⌘5 | Back to the chat |
| ⌘N / ⇧⌘N | New chat / new comparison (comparison needs Lab on) |
| ⇧⌘M | Choose model |
| ⇧⌘T | Turn tools on or off |
| ⇧⌘E | Export the chat as Markdown |
| ⌘L | Write a message |
| ⌘. | Stop generating |
| ⌥⌘↑ / ⌥⌘↓ | Previous / next chat |
| ⌘F | Search chats |
| ⌃⌘S | Show or hide the sidebar |
| ⌘, | Settings |
| ← / → or ↑ / ↓ | Previous / next step, on the Runs debugger |
| Space | Play or pause the Runs debugger |

Paste, drop or attach images in the composer to ask a vision model about them. Ollama's capability list and OMLX's model types decide which models can see; servers without capability metadata fall back to a name check. A model that can't see is told so before anything is sent, and Models marks which models read images. Runs keep a short note in place of each image, and forking a step puts the images back from the chat. When subagents are on, the `delegate` tool can pass the message's images to a subagent whose model can see.

When the agent asks to run a tool, Return allows it once and Esc denies it. Right-click or double-click a chat in the sidebar to rename it.

![A chat where the agent waits for approval to run a shell command](docs/screenshots/agent-light.png)

## Roadmap

1. ✅ Skeleton app talking to Ollama
2. ✅ Agent loop with built-in tools, approvals and a visible trace
3. ✅ MCP servers as tools, LM Studio and MLX backends, and fallback tool calling for models without native support
4. ✅ Side-by-side model comparison, saved agent profiles, and signed, notarized release builds

### Local-model phases

1. ✅ Local search and edits, and context budgeting (window, compaction, per-model sampling)
2. ✅ Fast/heavy routing, turn checkpoints with Revert this turn, and verify loops
3. ✅ Repository map in the prompt, and VRAM-aware Ollama loading
4. ✅ Local code index with `search_code`, macOS Seatbelt around `run_shell`, and MCP over Streamable HTTP with roots and stderr
5. ✅ Optional changeset review, and model bake-off on isolated workspace copies

The app is now organized around chat, recipes, and Models. Compare, Test, Runs and Lessons stay in Model Lab until you turn on Show Lab and learning. Local cost and energy estimates and a built-in lesson pack are still there.

## Run it

Prerequisites: macOS 13+, [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) (stable), Xcode Command Line Tools (`xcode-select --install`), and at least one model server running: [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai) (start its local server) or MLX (`pip install mlx-lm && mlx_lm.server --model <hf-repo>`).

```sh
npm install
npm run tauri dev
```

The browser preview gallery (`npm run dev`, then `http://localhost:1420/?preview=1`) scrolls, so screens taller than the window stay reachable.

Build a `.app` and `.dmg` (unsigned for now):

```sh
npm run tauri build
```

The database lives at `~/Library/Application Support/com.outrein.app/outrein.db`. Models Outrein stores itself (the built-in engine, lookup tables, voice, listening and image weights) start in that same folder. **Settings › Models › Models location** can put them on another disk; the database stays where it is. Ollama, LM Studio and other servers keep their own folders.

### App icon

Pip’s desktop icon is generated from `brand/outrein/dreamer.png` (1254×1254) placed on Apple’s macOS icon grid in `brand/outrein/app-icon.svg`. `npm run icons` rasterizes that tile once at 1024×1024, then writes every `.icns`, `.ico` and PNG size from that master with premultiplied Lanczos. It needs Node, the Tauri CLI from `npm install`, and Pillow.

```sh
npm run icons
```

The files land in `src-tauri/icons/` (what the app bundles) and `brand/outrein/desktop/`. Do not run `tauri icon` on the SVG itself: that rasterizes the embedded bitmap at each small size and makes Cmd+Tab look pixelated.

The etched Pip at the top of this page is cut from `brand/outrein/engraved-reference.png`. `python3 brand/outrein/readme-lockup.py` rebuilds the light and dark versions.

### Headless

The same binary runs prompts, probes, Lab experiments and card re-runs without a window and prints JSON, for scripts, cron and CI. Another app on this Mac can also ask a local model through `outrein companion`, and list or reopen the chats it saved. See [docs/companion.md](docs/companion.md). Install the command from **Outrein › Install Command Line Tool…**, or see [docs/headless.md](docs/headless.md):

```sh
outrein probes -m ollama::qwen3:8b --all --min-pass-rate 0.7
outrein --jsonl run -m ollama::qwen3:8b -w . "fix the failing test"
```

Tool calls set to Ask are refused unless you pass `--ask allow`, and command rules still apply. See [docs/headless.md](docs/headless.md).

### Bench

`npm run bench -- -m qwen4:latest` runs eight everyday agent tasks (fix a bug, add a feature, write tests, refactor, answer a question about code, file and data chores) against your local models and reports which finish, with time, steps and tokens. Run it before and after a change to the agent loop. See [docs/bench.md](docs/bench.md).

## Releasing

From the repo root on `main`:

```sh
npm run release                 # suggests the next patch and asks
npm run release -- 0.4.0        # or patch, minor, or major
npm run release -- --dry-run    # show every step, change nothing
npm run release -- 0.4.0 --publish
```

The script checks that you are on a clean `main` that matches origin, that the tag is new, that `gh` is signed in, and that the updater public key is set. If `CHANGELOG.md` has no `## [X.Y.Z]` section, it joins the notes in [`changes/`](changes/README.md), or drafts one from merged pull requests and commits since the last tag, and opens `$EDITOR` (or shows the draft and asks). Then it runs `version:set`, opens a pull request named `Release X.Y.Z`, merges it when its checks pass, tags `vX.Y.Z`, and pushes the tag. If it stops partway, run the same version again. `.github/workflows/release.yml` builds one universal app and attaches `Outrein.dmg`, the CLI tarball, `SHA256SUMS.txt`, `Outrein.app.tar.gz`, its `.sig`, and `latest.json` to a **draft** release. `--publish` watches that workflow, checks those files, and publishes the draft. `/releases/latest/download/latest.json` starts working only after the release is published and not marked prerelease. See [docs/releasing.md](docs/releasing.md).

Builds are ad-hoc signed until Apple Developer ID secrets are added (listed at the top of the workflow). With them, the same workflow signs and notarizes. Updater signing is separate: the public key is in `tauri.conf.json`, and the private key stays in `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. See [docs/updater.md](docs/updater.md).

## Layout

```
brand/outrein/       Pip master art, app-icon.svg, generated desktop icons
scripts/generate-icons.py  Rebuilds every app icon from the 1024 px master
scripts/art/feathers.py    Cuts Pip's engraved feather sheet for the marketing site
scripts/release.mjs        Cuts a release: changelog, version, tag, and publish
src/                 React + MUI frontend
  api.ts             Typed wrappers around the Rust commands
  App.tsx            Main window: Models, Compare, Test, Runs, and Chat
  useAgentRun.ts     Hook that runs the agent for one chat and tracks its events
  components/        Sidebar, model library, probes, inspector, chat, profiles, settings, the cost chip, and lessons
  lessons/           Lesson player logic. The pack itself lives in src-tauri/lessons
src-tauri/cost/      Chip wattage defaults and the hosted price table (local JSON, no network)
src-tauri/lessons/   Built-in lesson pack
src-tauri/engine/    Built-in image engine helper (server.py) and its hash-locked requirements
src-tauri/imagemodels/ Built-in image engine model catalog
src-tauri/src/
  lib.rs             Tauri commands and app state
  modelhub.rs        Models search: GGUF repos sized and vetted for this Mac
  catalog.rs         Model cards, plain-language summaries, spec rows, Hub cache
  huggingface.rs     Hugging Face search, model cards, config, and README benchmarks
  probes.rs          Probe definitions (JSON/TOML), scoring, and the probe runner
  packs.rs           Probe packs: manifest checks, no executable content, folder and git import
  cards.rs           Experiment cards, export, and similar-versus-different re-runs
  fingerprint.rs     Local fingerprint scoring: nine axes, confidence, and the probes still missing
  lineage.rs         Model family graph: cited and inferred links, cached in SQLite
  board.rs           This machine’s leaderboard: speed, time to first token, memory, score, watt-hours
  cost.rs            Energy and hosted-price estimates. Local price table, no network
  lessons.rs         Guided lessons: declarative packs, progress, no executable content
  predict.rs         Guesses before a probe run, and the running intuition score
  repro.rs           Model digest, Ollama version, and machine facts stored with a result
  trace.rs           Harness timeline: full request per step, recorded while a chat runs, or rebuilt from messages
  transcript.rs      Export a chat as Markdown, with tool calls folded in <details>
  failures.rs        Names a bad model turn: invalid JSON, unknown tool, bad arguments, truncation, repetition, ignored instructions
  fork.rs            Re-runs a saved model turn on a temporary workspace copy and links the branch
  git.rs             Git: commit applied changesets, add and remove worktrees
  agent.rs           Agent loop: stream, run tools with approvals, repeat
  context.rs         Token estimates, context-window compaction, sampling prefs
  think.rs           `<think>` blocks: stream them folded, omit them from history
  ignore.rs          `.gitignore` matching for list, grep, glob, the repo map, and the code index
  repo_map.rs        Capped workspace tree and top-level signatures for the system prompt
  index.rs           Workspace code index: chunk, embed with Ollama, store in SQLite, `search_code`
  tools.rs           Built-in tools, workspace sandboxing, macOS Seatbelt for the shell, permissions
  guide.rs, help.rs, status.rs  Bundled user guide, About Outrein note, outrein_help and outrein_status
  hooks.rs           Lifecycle hooks: user shell commands at turn start and stop and around each tool call
  nextstep.rs        Built-in turn-stop hook that suggests the next message for the composer
  vision.rs          Image input: which models can see, image checks, and notes in place of images for those that can't
  rules.rs           Shell command pattern rules (allow, ask, deny), checked before the run_shell permission
  skills.rs          Skills: SKILL.md discovery, the load_skill tool, slash commands
  wiki.rs            Project wikis: pages, index, log, sources and the wiki tools
  skillpacks.rs      Skill packs from GitHub: stage, preview, install, update; notes for Claude Code skills
  websearch.rs       Web search: SearXNG and Brave providers, the web_search tool
  imagegen.rs        Image tools: built-in, OpenAI-compatible, Draw Things and ComfyUI backends
  imageengine.rs     Built-in image engine: setup (uv, Python, mflux) and the helper process
  imagemodels.rs     Built-in engine's model catalog and Hugging Face downloader
  imageops.rs        transform_image: resize, crop, rotate, flip, convert, annotate
  imagereview.rs     See-and-redo: a vision model checks generated images
  subagent.rs        Subagents: definitions, the delegate tool, model choice and tool allow-lists
  headless.rs        `outrein run|probes|lab|card|list`: the window-less runner and its JSON output
  cli_install.rs     Installs `outrein` on PATH as a link to this app
  art.rs, art/       terminal logo and ASCII plates for the CLI (`outrein art`)
  mcp.rs             MCP client: stdio and Streamable HTTP, workspace roots, stderr capture
  backend.rs         Model servers config, `backend::model` keys, listing across servers
  ollama.rs          Ollama client (model list, loaded models, embeddings, NDJSON chat, keep_alive)
  openai.rs          OpenAI-compatible client (SSE streaming, tool-call reassembly)
  prompt_tools.rs    Prompt-based tool calling for models without native support
  profiles.rs        Agent profiles and per-chat tool allow-lists
  router.rs          Fast/heavy model choice for a step
  verify.rs          When to run a profile's verify command, and how its output is shown
  checkpoint.rs      Snapshots taken before an edit, and Revert this turn
  diff.rs            Unified diffs and hunk apply/reject
  changeset.rs       Pending review: stage, read-through, apply or reject, verify after apply
  bakeoff.rs         Sequential model bake-off on temporary workspace copies
  lab.rs             Harness A/B lab: one dial, repetitions, scorecard, saved experiments
  tokens.rs          Token log probabilities, confidence stats, divergence, and the recall-map generator
  db.rs              SQLite schema, migrations and queries
  import/            ChatGPT and Claude export importers
```

The frontend never talks to Ollama or runs tools directly. Model calls, the agent loop, tools and permission checks all live in the Rust core.

## Tests

```sh
npm run build                                       # type-check + bundle the UI
npm test                                            # Vitest, including the cost chip, lessons, the fingerprint radar, the family graph, cards, the leaderboard, prediction, the token lens, the lab scorecard, and the release script
cargo test --manifest-path src-tauri/Cargo.toml     # Rust tests, incl. agent runs against a fake Ollama and a fake MCP server (needs python3)
                                                    # Changeset review, bake-off, Hub fixtures, the probe runner, traces, and forks use no network
```

## Community

Outrein is free and MIT licensed. Docs, recipes, and small, well-tested changes are welcome.

- [Contributing](CONTRIBUTING.md): setup, tests, the `mac-ci` label, migrations, and pull requests
- [Code of Conduct](CODE_OF_CONDUCT.md)
- [Good first issues](docs/community/good-first-issues.md)
- [Discussions](docs/community/discussions.md): how to enable them, and the suggested categories
- [Shared recipe gallery](gallery/README.md)
- [Launch drafts](docs/launch/README.md): Show HN, Reddit, Product Hunt, social posts, and a demo script. Nothing there has been posted.
- Site: [outrein.com/contribute](https://outrein.com/contribute)

Questions belong in GitHub Discussions once they are enabled. Bug reports should name the model, the server, and the macOS version.

## License

MIT

