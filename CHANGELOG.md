# Changelog

All notable changes to Outrein are written down here. Each release on GitHub uses the section for its version as its notes. Versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

- **Give an assistant its own library.** Open an assistant and choose **Library**, or pick "Wren's library…" from the name in the message box or "Wren's Library" in ⌘K. Drop in what you'd hand a new colleague: a style guide, past work you like, a price list, a logo. Short files are read with every message and long ones are looked up when they matter, and you can change which. Click a file to see the text the assistant reads. The try-out beside it uses the library too, so you can check what it learned. In a chat, say "keep this in your library" and it saves the file for later chats, once you say yes. Files stay on your Mac in an ordinary folder, and backups include them. See [docs/assistant-library.md](docs/assistant-library.md).
- **Type @ to bring something into a message.** A menu opens over the message box with your assistants, the files and folders this chat can use, the project's files, and your recipes; keep typing to narrow it. A file goes along with its text, and a chip shows how many tokens it takes. A folder goes along as a map of what is in it. A long file is cut to fit the model's window, and the model is told where to read on. Name an assistant, as in "@Rook check this", and they answer that one message on their own model, then the chat goes back to who it was with. A recipe gives the model its steps to follow without starting a guided run. See [docs/mentions.md](docs/mentions.md).
- **Back up everything, restore it, or start fresh.** Settings › General › Your data saves your chats, projects, memory, assistants and settings to one file, then reads it all back to be sure it works. Restore it here or on another Mac. Models are listed to download again, and saved keys stay out. **Start fresh** shows Outrein as a new person sees it, and unlocks once a backup has been checked. Neither one deletes anything: what you had is set aside, and **Bring back** returns it. The first run can restore a backup too, and `outrein backup save`, `check` and `restore` do it in a terminal. See [docs/backup.md](docs/backup.md).
- **Free disk space matches Finder.** Outrein counted only the space nothing uses, and left out what macOS clears by itself when the disk gets low, such as caches and local Time Machine snapshots. So it could say 22 GB were free when Finder said 59, and refuse a model that fits. It now shows and checks Finder's number everywhere. If the disk runs low during a download, Outrein waits up to a minute for macOS to clear space. If that isn't enough, it stops with about 1 GB still free, says why, and keeps what came down.
- **Bring chats from ChatGPT or Claude.** File › Import from ChatGPT or Claude…, ⌘K, Settings › General, or Set up later on Home. Drop the export, check the preview, and import. Titles, times and the branch you last saw come across. Claude projects become Outrein projects. The same export can be imported again without duplicates. Dreaming leaves the imported chats alone unless you ask it to learn from them. Everything stays on this Mac. `outrein import PATH --dry-run` prints the same summary. See [docs/import.md](docs/import.md) and [docs/switching.md](docs/switching.md).
- **The first five minutes.** The first run is two screens: one model that fits this Mac, or the models a server already has, then a chat. Download progress shows size, speed and time left, and you can pause, resume, or keep exploring. Failures say what happened and one thing to try. Listen, the command line tool, and dreaming wait on Home under Set up later. Settings › General can show the first run again. A Homebrew cask installs the release disk image from the [mrlynn/homebrew-outrein](https://github.com/mrlynn/homebrew-outrein) tap; see [docs/install.md](docs/install.md).
- **See everything that's running, in one place.** The line at the bottom of the sidebar now says what Outrein is working on, with an amber dot. Click it, press ⇧⌘A or choose View › Running Now for the whole list: chats, goals, Ratchet, Sleep, job kits, probes, Lab tests, downloads and calls. Each one shows the step it is on, how far along it is, how long it has been going and which model it uses. Stop it there, or click it to go to it. Commands started with `outrein` in a terminal are listed too. The list also shows which models are in memory. The menu bar's Working section lists the same jobs. Lab tests, bake-offs and Ollama downloads can't be stopped from the list yet.
- **Assistants are one click away.** They stand on the box you type in on Home, beside Pip: click one and it takes Pip's place, with its own greeting and a line on what it can and can't do. The assistant's name is now in every chat's message box instead of under Tools, replies say who wrote them, and Recents shows who a chat was with. "Ask" in ⌘K starts a new chat with an assistant instead of changing the one you have open. Going back to Pip puts back the model and tools you had. Three come with the app: **Wren** edits your writing, **Rook** reviews code, and **Scout** looks things up. Change or delete them as you like; assistants you made are still there.
- **Make an assistant by answering four questions.** Its name, what it should help with, how it should sound, and what it may do. Pick a bird, a few words for the voice, and write something it would say. Talk to it on the right while you set it up, before anything is saved. A new assistant can only read files until you switch more on, and one that may change files shows you each edit first. The fast and heavy models, the check command and the full tool list are under More settings. An assistant is now also told its own name.
- **Your assistants come along to any app.** ⌥Space opens the Quick Ask panel with whoever you asked there last. Press Tab for the next one, or click a bird. The pin, or ⌘P, keeps the panel open while you work in another app, and ⌘Return carries on in a full chat with the same assistant. An assistant with a model of its own uses it there too. The menu bar has **Ask an Assistant**, which opens the panel with the one you pick. In the panel they only talk; files and the web need the full chat.
- **Choose a model by how it does the assistant's work.** The assistant sheet lists the models on your Mac with how many of 12 real jobs each one passed, how fast it was and what it didn't manage. The jobs match what the assistant is for: writing for Wren, engineering for Rook, knowledge work for Scout, and a suggestion you can change for one you make. **Test** tries a model once at each job, one model at a time, and shows its progress in the sidebar; **Test more** goes round twice again to tell luck from skill. When the difference could be luck, it says so. Stopping a test, or quitting Outrein, keeps what it did so far. See [docs/kits.md](docs/kits.md).
- **Pip can listen to a call.** Choose **Listen to a call** on Home, in ⌘K or in the menu bar during a Zoom, Meet or other call, and what is said appears beside a new chat as people speak, with your side and theirs kept apart. Ask about the call while it goes on, and press **Write the notes** afterwards for what was decided, who does what and what is still open. Nothing joins the call, so tell people first; the panel has a line to copy. The transcription runs on your Mac, the sound isn't kept, and Sleep leaves these chats alone. Needs macOS 14.4. The first time, Pip asks for the two models it needs, 1.1 GB together, and shows the download until it's done. `outrein listen --app zoom` does the same in the terminal. See [docs/listen/try-it.md](docs/listen/try-it.md).
- **Pip tells the people on a call apart.** Lines from the other side say Speaker 1, Speaker 2 and so on as they come, for up to eight people. Click one to say who it is, and the name shows on every line, in Pip's answers and in the notes. NVIDIA's Nemotron 3 Diarization does this on your Mac. Nothing about a voice is kept after the call.
- **The first run asks whether Pip should listen to your calls.** Say yes and it checks for the two models that takes, one for the words and NVIDIA's Nemotron to tell people apart, downloads what's missing next to your first chat model, and follows it to the end. If a download stops or fails, it says why and offers to carry on. The question only comes up on Macs that can listen (macOS 14.4 or later). Already set up? Choose Show Welcome… in ⌘K, or Listen to a call.
- **A model download stays in sight until it's done.** A model downloading into the built-in engine, from the first run, the Model hub or Settings, now shows at the bottom of the sidebar on every screen, with its progress and time left. With the sidebar hidden, a small ring sits beside the sidebar button. When the model is ready, the card says so and offers a chat with it. If the download stops, fails or Outrein quits, the card stays, says why, and picks up where it left off.
- **Job kits say why a try didn't finish.** A model that did the work but never wrote a reply now shows as "No final answer was produced" in the report. Three checks that marked good answers wrong are fixed: a sign-off on one line, a rise worked out correctly from the source, and working shown above the final answer.
- **See what a model can do before you download it.** A model's page in the Model hub now shows how it did on real jobs in engineering, writing, knowledge work, science and video: what it passed every time, what it passed sometimes, how long a job took and which ones it missed. Qwen4 35B, Qwen3.5 9B and Llama 3.2 3B have scores so far. Once a model is on your Mac, **Test it here** runs the same jobs, and your result replaces ours.
- **Job kits accept more good answers.** Seven more checks marked right answers wrong. A model may now say which clause doesn't apply, that traffic wasn't measured, why a disabled route was left out, or add its reasoning where the job didn't ask for only the answer. "2 tools" counts as known when the source says "two tools".
- **Fewer blank replies from thinking models.** Some models, such as Qwen 3.5 9B on Ollama, work out the answer while thinking and then stop without writing it. Outrein now hands the model its own thinking and asks for the reply, instead of asking it to start again.

## [0.6.0] - 2026-12-23

- **A look that runs through the whole app.** The landscape on Home fills the width of the window, and Pip stands on the box you type in. Titles are set in Source Serif 4, a book face that suits the engraving, and everything you press or read stays in the Mac's own font. Amber now means something is running or waiting for you, so green is left mostly for things you can press. Section labels are quiet sentence case instead of small green capitals. Replies in chat are a size larger, and the Tokens button shows when you point at a step.
- **See a model get better in the Ratchet logbook.** Each score is a row of ticks, one for every test run, with the runs a change won in amber and the ones it lost in red. Changes waiting for you come first, each with its own Review button.
- **Ratchet says which project it is on.** The logbook opens with "Running now on" the project, with its live log, and every cycle leads with its project, which opens that project's Ratchet tab. Other projects say where the run is instead of looking busy themselves, and the menu bar names the project too.
- **See what a Ratchet run is doing.** While a run goes, the Runs card shows a live log: the part it is in, the bench task or tool call it is on and for how long, how many are done, and every step so far with whether it passed. Finished cycles keep their log for 30 days behind **Show Log**, on the Runs card and in the logbook, and `outrein ratchet log PROJECT` prints it. Held-out tasks are only counted, never named or scored. See [docs/ratchet-cycle.md](docs/ratchet-cycle.md).
- **Job kits: will this model do my work?** Five sets of 12 real jobs, for Engineering, Writing and communication, Knowledge work, Science and data, and Video work. Each job has automatic checks, so no model judges another. `outrein kits run` tries every job three times with different names and numbers, one model at a time, and says what went wrong. See [docs/kits.md](docs/kits.md).
- **Install the command line tool from the app.** Outrein › Install Command Line Tool… puts `outrein` on PATH as a link to this copy of the app. Settings › General shows whether it is installed. The same install is `outrein install-cli`. A file that is not Outrein is never overwritten. See [docs/headless.md](docs/headless.md).
- **Before and after, for the adaptive harness.** `outrein prove` and Lab › Before and after run the same probes and bench tasks twice per model: Baseline, with the adaptive harness off, and Adaptive, with today's defaults. The report leads with a plain sentence and calls a gap inside the noise no clear difference. See [docs/adaptive-harness/proof.md](docs/adaptive-harness/proof.md).
- **A retry no longer breaks the chat on the built-in engine.** When a model ran over its length limit twice in one turn, the next request ended in two replies in a row, and the engine refused it with "Cannot have 2 or more assistant messages". Replies in a row are now sent as one, and a retry starts a fresh reply instead of carrying on the discarded one.

## [0.5.2] - 2026-12-23

- **A run you can read like a landscape.** Runs draws the selected run above its steps. Width is time, and the ground rises as the model's context window fills. Dark hatching is the model at work, a dotted trail is a wait for you, a curl is a repair or a stop, and a subagent gets its own small land below the wait it caused. Pip walks to the current step, and a click on the land or a label opens that step. Long waits are drawn shorter and marked with a break, so the rest stays readable.
- **Runs lists every step, in order.** Steps used to be grouped by type, which hid the order they happened in. Git, computer use, plan mode, image review and the run's outcome were recorded but never shown; they are listed now, in old runs too.
- **More room for recent chats in the sidebar.** Rows sit closer together, and the Start, Library, Lab and Night headings are gone. Everything below Search now scrolls as one list, so Recents is never squeezed into a sliver, and a search gets the whole height. Model Lab folds away when you leave its screens unless you opened it yourself. With more than five projects, the ones used last are listed and the rest sit behind "more".
- **Suggestions learned from use.** When a model keeps failing the same way in Runs, or a Lab experiment shows one setting clearly beat another, its "Tuned for this model" list suggests a change and shows the evidence. Accept makes the change, Dismiss keeps it away until there is much more evidence, and nothing changes on its own. Suggestions share one list with Ratchet's backlog, so the two never raise the same failure twice. See [docs/adaptive-harness/learning.md](docs/adaptive-harness/learning.md).
- **A bigger model, when a small one falls short.** When a turn gets stuck, or needs tool calls, code or JSON that the model did badly at in its probes, the chat can offer to continue with a bigger model you already have that fits in memory. It says why and what is known about that model, and nothing switches without a yes. Goals and headless runs can do the same when stuck if you turn it on in Settings › Agent & Tools (or `outrein run --handoff on`). See [docs/adaptive-harness/handoff.md](docs/adaptive-harness/handoff.md).
- **A quick look over the answer, for models that need it.** A model that missed instructions in its probes now checks its answer once against your request and what its tools found, and fixes clear mistakes. A small note says when it did, and Runs keeps the first draft and shows the extra time. It never runs when a verify command already checks the work, and you can switch it on or off for any model. See [docs/adaptive-harness/self-check.md](docs/adaptive-harness/self-check.md).
- **Settings tuned to each model.** Outrein now uses what it measured about a model on this Mac to choose how it calls tools, how long its instructions are, when long chats are summarized, which tools it sees, and its temperature. The model page and a chip in the chat list each one with its reason, and you can change it, give it back, or turn tuning off. A setting you chose is never changed, and one measurement is never enough to change anything. Tool probes now also try describing the tools in the prompt, so they take a little longer. See [docs/adaptive-harness/tuning.md](docs/adaptive-harness/tuning.md).
- **A stuck turn stops calmly, in every chat.** Outrein now notices near-identical calls, going in circles, one tool that keeps failing, tool calls that can't be run, and replies that keep hitting the length limit, as well as exact repeats. The model is warned first. If it carries on, it sums up where it got to, and the chat offers: Try again with a hint, Use a stronger model, Break it into smaller steps, or Keep the best answer. Runs records each stop and why. A second over-long reply in one turn now ends this way instead of with an error. Headless runs report the reason as `stuck`. See [docs/adaptive-harness/guard.md](docs/adaptive-harness/guard.md).
- The built-in engine now gets two minutes to start instead of 30 seconds, because a Mac can take longer than that the first time it opens a new program. An engine that stops while starting is still reported at once.
- Ratchet no longer says a run is already going just after one has finished.
- Recipe runs share one layout: title and stage stepper in the header, the Now card with the conversation, a centered reading column when there is no work surface, and a resizable split when Poetry Studio is open. The Files pane docks on the right and stays hidden until the chat has files. Recipe chats hide the work-duration line and the token strip. If the person asks to skip ahead, `skip_stage` marks the left-behind stages as skipped and moves the stepper and Now card to the stage being taught.
- Poetry Assistant no longer fills the chat with repeated “Scan meter the lines” rows. Common meter maps 8/6 lines even when a short line is scanned alone or a stanza arrives as one string. An initial trochee or a feminine ending counts as Close. A rhyme miss no longer reports that the lines left the pattern. A recipe turn scans the meter at most twice, then stops, keeps the best draft on the Poetry Studio work surface, and says what you can do next. Consecutive calls of the same tool fold into one quiet line. `set_poem_form` locks the form and advances the Form stage. Preview of a stopped loop: `?preview=1#poetry-loop`.
- Opening a Poetry Assistant chat whose last tool step never finished no longer blanks the window. The unfinished step is marked `This step didn't finish. Retry?`. Arc edits stay on the approval cards: a typed approval does not apply them, and `apply_edit` says so while cards are waiting. Meter scans and recipe reads run off the window thread.

## [0.5.1] - 2026-12-22

- The release workflow turns on updater artifacts with `tauri build --config`, so a tagged build produces `Outrein.app.tar.gz` and its signature. After a failed release whose tag already exists, cut the next patch, for example `npm run release -- 0.5.1 --publish`.

## [0.5.0] - 2026-12-22

- The Dream Journal's Nights column lists one row per day, with a short summary and a single review badge. Empty runs stay folded into the day unless you choose Show empty runs.
- **Recipes.** A recipe is a local folder of JSON and Markdown that walks a chat through stages, with its own tools and privacy. Recipes is in the sidebar and in ⌘K. Preview seeds a short sample; a full run can pause and resume. **Poetry Assistant** is the first starter: five stages, a visual meter strip, a Story Map, approval cards, and export. Meter, stress, and rhyme are checked in Rust from the CMU Pronouncing Dictionary. See [docs/recipes.md](docs/recipes.md).

## [0.4.0] - 2026-12-22

- `npm run release` cuts a version from the repo root: it checks `main`, drafts changelog notes if needed, sets the version, tags, and can watch the Release workflow and publish the draft.
- If `$EDITOR` is unset or cannot be opened, `npm run release` shows the drafted changelog notes and asks whether to use them.
- The Update ready sheet shows release notes as formatted text: headings, bullets, bold, italic, inline code, and links that open in the default browser.
- Outrein can update itself with Tauri's updater. It checks quietly after launch and every few hours, **Check for Updates…** is in the Outrein menu, and a downloaded update waits in the sidebar until you choose **Restart to Update**. Settings › General can turn automatic checks and downloads off. The command line never updates. Users on 0.3.0 install the first updater-enabled release by hand once; later versions can update in the app. See [docs/updater.md](docs/updater.md).
- Runs lists every saved turn of a chat, and opens one turn at a time. Allow, Always allow, Deny, and Stop on an approval card are permission steps with how long the card waited. Tool results keep how long the tool ran, so the waterfall widths match. Export JSON saves the open trace.
- The macOS app icon is rebuilt from a 1024 px master with Lanczos downscales, so Pip stays sharp in Cmd+Tab, the Dock, Finder and Spotlight. `npm run icons` regenerates every size.


- **Pip shows you in.** The first time Outrein opens, Pip asks what to call you, what you came to do and how you like your answers, while the app checks the engine, this Mac and the models you already have, and shows each result as it lands. Your answers go into Settings › Memory, on this Mac, so models know them from the first chat. Skip it at any point; Show Welcome… in ⌘K brings it back.
- **Models you already have.** Outrein looks where Ollama, LM Studio, oMLX, Hugging Face tools, llama.cpp, Jan and GPT4All keep models, and in folders you add. The built-in engine links a GGUF it can run instead of copying it, so it takes no extra space. For the rest it says why: MLX weights, a missing file, or a model only Ollama can read.
- **Or a first download**, picked for this Mac's memory, free disk and what you came to do. The questions go on while it downloads, and you can go in early: it keeps downloading, and Home shows how far it is.
- **The model says hello.** The last screen is the model's own first words on your Mac, with how fast it ran, and prompts that fit what you came for.


- Explore is now the **Model hub**, in the sidebar for everyone (⌘1), not only with Lab and learning on. A list sits beside the model's page, so you can look through models without losing your place.
- **Discover** searches GGUF models on Hugging Face and sizes each one against the memory this Mac has for models. What doesn't fit is held back until you ask for it. Filter by tools, images, reasoning and coding; sort by recommended, trending, downloads, likes or newest. Browsing leaves out uncensored re-uploads and merges and shows each model once; a search shows them, marked.
- **One picker for every version** of a model, with its full download size (all shards and the vision file), whether it fits, and what its quantization costs in plain words. Download puts it in the built-in engine, keeps going while you look around, and ends in Chat with it. Install with Ollama is still there.
- **On this Mac** lists what your model servers offer and what is already on disk from Ollama, LM Studio, oMLX, the Hugging Face cache and folders you add. Use in Outrein runs a GGUF it found without a second copy.
- File sizes now show on GGUF model pages, and quantizations such as Unsloth's UD-Q4_K_XL are recognized.

## [0.3.0] - 2026-12-21

### Built-in engine

- Outrein now carries its own model engine: llama.cpp's `llama-server`, built for Apple silicon (Metal) and Intel, inside the app. It runs GGUF models with no Ollama, LM Studio or oMLX installed, and shows up in the model picker as **Built-in**. It starts the first time you use one of its models, keeps one model in memory, unloads it after ten idle minutes, and stops when Outrein quits. It listens only on this Mac, with its own key.
- Settings › Models › Built-in engine lists its models, adds a GGUF file from disk (a hard link when it can, so no second copy), deletes one, restarts the engine and shows its log. Ollama, OMLX, LM Studio and MLX work as before.
- **Get a model without leaving Outrein**: the welcome and Settings › Models suggest a model that fits this Mac's memory (gpt-oss, Qwen3, Qwen3 Coder or Gemma 3) and download its GGUF from Hugging Face into the engine. Downloads are pinned to one revision, resume where they stopped, are checked against the Hub's SHA-256, and need room on disk before they start. The welcome no longer asks you to install a model server first.
- **Explore › any GGUF repo**: Get for Built-in downloads the suggested quant (or any file in the GGUF list) into the engine, with every shard of a split model and the vision projector when the repo has one.
- Building from source: `npm run engine:build` builds the engine for this Mac (needs CMake). Without it the app still builds, and Settings says the engine isn't included.

### Ratchet on your own project

- In a project that isn't an Outrein checkout, the charter is measured by the project's own commands. Outrein finds them in the folder (tests, type check, lint, build for npm, pnpm, yarn, bun, Python, Rust, Go and Make), suggests them while you hone the goal, and drafts the charter from them, with fix and tidy lanes and draft pull requests. Edit them as rows, with a pattern that reads a number such as the test count.
- **Runs on your project's code.** Failing commands become fix and tidy items. Each cycle fixes one on its own branch, guarded from your existing tests, CI, lockfiles and tool config, rejected if it silences a check, then runs your commands on the change and on `main`. Kept only when no gate broke, no number got worse (fewer tests counts) and something got better; kept changes open as draft pull requests.
- **Where It Stands**: Measure Now runs the commands on `main` in a separate worktree (never your folder), with setup cached by lockfile, and shows what passes, the numbers, and why something failed. Headless `ratchet detect` and `ratchet measure`.

### Self-improvement

- The app ships its own bench, so Self-improvement runs in any project, not only an Outrein checkout. A project's own `bench/` still wins. The bench finds Homebrew or nvm Node when the app is opened from Finder, and says plainly when Node isn't installed. Bench drafts now run only in an Outrein checkout.

## [0.2.0] - 2026-12-21

### OMLX

- Add OMLX as a first-class server in Settings → Models (off by default, `http://localhost:8000/v1`, API key supported). Outrein reads each model's type, image support and context limit from OMLX, and Test connection explains missing metadata or bad credentials without echoing keys.
- Validate native tool calls strictly: tool-call markup left in plain text and calls with empty or malformed arguments are rejected before anything runs, and the model gets one bounded chance to repair them.
- Recover from cut-off generations and shell syntax errors inside the run's original step and time budget, with specific feedback, and never re-run an identical failed command.
- Track completion and verification more carefully: a run only counts as verified when the configured check actually passes; a failed check reopens work within the same limits.
- Known limit: qualification against fresh coding tasks shows Qwen3-Coder-30B on OMLX is not yet reliable for unattended work (see docs/omlx-tool-protocol.md and docs/verification-planning.md).

### Also in this release

- Add `outrein tui` with a shared agent runtime, terminal-safe capabilities, streamed activity, a multiline composer, model/session pickers, tool details, and interactive approvals.
- Bring Pip into the terminal with sprite/text animations, gestures, an offline comparison preview, tunable global/workspace timings, automatic reload, and an in-session settings panel.
- Prevent concurrent runs in the same conversation across desktop, headless, and terminal clients using an OS-backed session lock.
- Reduce flashing in the native Pip animations.

- Group Dream Journal nights into collapsible weeks, months, and years, with pending-review counts and access to history beyond the latest 60 nights.

- Explore memories, thoughts, and context in a navigable Knowledge graph with expandable connections, readable labels, breadcrumbs, and side-by-side details.
- Review cross-project synthesis ideas, follow their source citations, and turn kept ideas into draft tasks.
- Add the Morning Chronicle and configurable news sources, including Tavily-backed search.

## [0.1.0] - 2026-12-17

The first public release. Outrein is a native Mac agent harness for open-weight models that run on your own machine.

### Highlights

- **Local models, one picker.** Ollama, LM Studio, MLX (`mlx_lm.server`) and any OpenAI-compatible server such as llama.cpp or vLLM. Nothing needs a cloud model.
- **A real agent loop.** Tools for reading, searching and editing a workspace, a shell wrapped in macOS Seatbelt, web fetch and search, MCP servers, skills and slash commands, subagents, and Allow / Ask / Deny approvals you answer with Return or Esc.
- **Projects.** Threads with a project chat, a wiki per project, and folders you approve once.
- **Learn how it works.** Explore models in plain language, fingerprint them on your own machine, compare two to four side by side, run probe suites and harness A/B labs, read every step in the Runs debugger, and follow the built-in lessons.
- **Sleep and Dream.** Overnight, Pip reviews recent work and proposes memory and wiki changes that wait in the Dream Journal for your review in the morning.
- **Ratchet.** An opt-in self-improvement loop with a charter you approve, measured against the current build.
- **Computer use.** The agent can see and press other Mac apps, with pictures, a pointer model and hard limits.
- **Pip.** The engraved companion who lives in the app, the menu bar and the CLI.
- **Headless CLI.** The same binary runs prompts, probes, labs and goals from the terminal and prints JSON. See [docs/headless.md](docs/headless.md).
- **Plugins.** Install skills, slash commands and MCP servers from one folder, in the Claude Code and Agent Plugins layouts.
- **Appearance.** Light, Dark or follow the system, in an engraved, sea-glass look.

### Known limits

- macOS 13 or later only. The app is built as one universal binary for Apple Silicon and Intel.
- No automatic updates yet: download new versions from the Releases page.

[0.6.0]: https://github.com/mrlynn/outrein/compare/v0.5.2...v0.6.0
[0.5.2]: https://github.com/mrlynn/outrein/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/mrlynn/outrein/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/mrlynn/outrein/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/mrlynn/outrein/compare/v0.3.0...v0.4.0
[Unreleased]: https://github.com/mrlynn/outrein/compare/v0.6.0...HEAD
[0.3.0]: https://github.com/mrlynn/outrein/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/mrlynn/outrein/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/mrlynn/outrein/releases/tag/v0.1.0
