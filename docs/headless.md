# Headless runner

The app's own binary doubles as a command-line tool. When its first argument is a command name, such as `run`, `goal`, `probes`, `lab`, `card`, `list`, `transcript`, `ratchet`, `fitness`, `prove`, `kits`, `route`, `listen`, `companion`, `note`, `install-cli` or `uninstall-cli`, it runs that command in the terminal instead of opening a window. Most of these commands print JSON, and the full set is listed in the Commands table below. The exceptions are `tui`, which opens interactive chat in a terminal, and `art`, which prints the wordmark. It uses the same database as the app, so runs, probe sessions, Lab experiments and cards it makes show up in Runs, Test and Cards.

In the app, choose **Outrein › Install Command Line Tool…**. That adds `/usr/local/bin/outrein` as a link to this copy of the app, so later updates in the same place keep working. If macOS needs an administrator password, it asks. You can also install for this user only, at `~/.local/bin/outrein`. Settings › General shows whether the command is installed.

The same install is available from a terminal:

```sh
# After the app is in Applications, from the copy inside the bundle
/Applications/Outrein.app/Contents/MacOS/outrein install-cli
# No administrator password: ~/.local/bin/outrein
/Applications/Outrein.app/Contents/MacOS/outrein install-cli --user
```

If you prefer to make the link yourself:

```sh
ln -s /Applications/Outrein.app/Contents/MacOS/outrein /usr/local/bin/outrein
```

```sh
# During development
cargo run --manifest-path src-tauri/Cargo.toml -- list models
```

Interactive chat is available through [`outrein tui`](tui.md). It requires a terminal and uses interactive approvals.

## Why one binary

A second binary would have to be shipped as a Tauri sidecar, built per target triple and signed separately, and it could drift from the app's database schema. A mode in the same binary is always the version of the app you installed and adds nothing to bundle. A plain launch still opens the window; `tui` selects the interactive terminal client.

## Commands

| Command | Does |
| --- | --- |
| `run [PROMPT]` | Sends one prompt through the agent loop. Reads the prompt from stdin when it is omitted or `-`. |
| `goal OBJECTIVE --check CMD -w DIR -m MODEL` | Works toward a goal, turn after turn, until the check command exits 0. See [Goal mode](goal.md). |
| `probes -m MODEL [-p ID] [--pack NAME] [--all]` | Runs probes against one to four models. |
| `lab --spec FILE` / `lab --rerun ID` | Runs a Lab A/B experiment from a spec (the JSON the Lab tab sends; `-` reads stdin), or re-runs a saved one. |
| `card rerun ID` | Runs a card's recipe again and compares the fresh scores with the saved ones. |
| `card export ID` / `card import FILE` | Prints a card's portable JSON, or saves one. |
| `list models\|probes\|packs\|profiles\|cards\|labs\|sessions\|rules\|chats\|goals` | Prints what the app knows about. |
| `transcript ID [-o FILE] [--no-tools] [--max-result N]` | Exports a chat as Markdown: messages, models and tool calls with results. Without `-o` the Markdown is in the result's `markdown` field. |
| `ratchet charter\|show\|approve\|reset PROJECT` | The self-improvement charter. See [Ratchet](ratchet.md). |
| `ratchet backlog PROJECT [--collect]`, `ratchet add`, `ratchet item ID ACTION` | The self-improvement backlog: collect ideas, add your own, approve, park or drop them. See [Backlog](backlog.md). |
| `ratchet run PROJECT`, `ratchet status PROJECT`, `ratchet log PROJECT [--cycle CYCLE]`, `ratchet apply\|discard CYCLE`, `ratchet stop`, `ratchet digest PROJECT [--days N]`, `ratchet nightly PROJECT on\|off` | Ratchet cycles: a settings change (tune) or a code change on a branch (fix, tool), measured against the current build, then waiting for you. See [Cycles](ratchet-cycle.md). |
| `fitness --baseline BIN --candidate BIN -m MODEL` | Compares two builds on the bench, tier by tier, and says whether to keep the candidate. See [Fitness](fitness.md). |
| `prove [--models a,b] [--repeats N] [--suite quick\|full\|help] [--out DIR]` | Runs each model twice, Baseline and Adaptive, and writes a plain report. `--suite help` scores questions about Outrein itself. See [Before and after](adaptive-harness/proof.md) and [Asking Outrein about itself](help.md). |
| `kits list\|show\|check`, `kits run -m MODEL [-k KIT] [-j JOB] [--repeats N] [--out DIR]` | Job kits: real jobs for one kind of user, with pass or fail checks. See [Job kits](kits.md). |
| `route "MESSAGE" [--image] [--file PATH] [--kit KIT] [--care quick\|balanced\|careful] [--chat ID]`, `route --notes` | Says which model Auto would pick for a message and why, without running it. `--notes` compares Auto with the models you chose yourself. See [Auto](auto.md). |
| `listen [--app zoom\|meet\|chrome\|…] [--mic NAME] [-o FILE] [--keep-audio DIR]`, `listen --check`, `listen --list`, `listen --file WAV` | Turns a call into text on this Mac as people speak. Needs macOS 14.4. Lines go to stderr, or to stdout as events with `--jsonl`; the result is a report. Ctrl-C stops it. `--check` settles the permissions and exits 3 when something can't be heard. An early test: see [Try Listen](listen/try-it.md). |
| `note <tool>` | Leaves a note for [Roost](roost.md#notes-from-other-tools) from another tool's hook, read from stdin. The plugins that Outrein adds to Claude Code and Codex run it. The tool is `claude-code` or `codex`. It prints nothing and always succeeds. |
| `companion` | Lets another app on this Mac ask a local model questions, have the answers said, and list or reopen the chats it saved, one JSON message per line, until its input closes. See [Companion connection](companion.md). |
| `install-cli [--user]` | Puts `outrein` on PATH as a link to this app. `--user` writes `~/.local/bin/outrein` and needs no administrator password. Prints plain status. If `/usr/local/bin` needs administrator rights and this is not a terminal, it prints the `sudo` command instead of asking. |
| `uninstall-cli` | Removes the `outrein` link only when it points at an Outrein binary. Never deletes a different file at that path. |
| `sleep -m MODEL` | Runs a real Sleep night, the same one the app runs: memory changes wait in the Dream Journal for Morning review, and facts go into the wikis of projects that have one turned on. Prints the night's journal entry, whose `night.status` says done, woken or failed. |
| `sleep --dry-run -m MODEL` | Sleep mode, Phase 0: reads recent chats, memories and projects and prints the memory and wiki changes a night would propose, with timings. Writes nothing. See [Sleep Phase 0](#sleep-phase-0). |
| `import PATH [--dry-run]` | Imports chats from a ChatGPT or Claude export (zip, folder, or `conversations.json`). `--dry-run` prints the summary and writes nothing. See [Import](import.md). |
| `recipe export ID PATH` | Writes one recipe to a `.outrein-recipe` file. Built-in recipes can be exported too. |
| `recipe import PATH [--dry-run] [--replace] [--keep-both]` | Reads a `.outrein-recipe` file. `--dry-run` prints the preview and writes nothing. If the id is already here, pass `--replace` or `--keep-both`. Built-in ids are never overwritten. |

Useful `run` options: `--model` (a `backend::model` key from `list models`), `--workspace DIR` (without it, tools work in the chat's scratch folder, `~/Library/Application Support/com.outrein.app/scratch/<chat id>`), `--add-dir DIR` (repeatable: another folder the tools may use, saved on the chat; a headless run never asks for other folders, so they stay closed), `--profile NAME`, `--conversation ID` to continue a chat, `--plan on|off`, `--review on|off`, `--subagents on|off` (offer the delegate tool whatever Settings say), `--skills on|off` (offer the skills catalog and `load_skill` whatever Settings say; a prompt starting with `/name` loads that skill either way), `--web-search on|off` (`off` hides `web_search`; `on` offers it when a provider is set up in Settings, and it is an Ask tool, so pair it with `--ask allow`), `--memory on|off` (`off` leaves out About you, memories and the `remember` tool for a clean run; on follows Settings › Memory), `--image-gen on|off` (`off` hides `image_generate` and `image_edit`; `on` offers them when an image backend is set up), `--image-review on|off` (a vision model checks each generated image and can ask for a redo), `--commit MESSAGE` (with `--review on --edits apply`, commit the applied files to git), `--max-steps N` (tool steps the turn may take before it stops without an answer, 5 to 500, or 0 for no limit; defaults to the Settings value, and to 50 when Settings say no limit, since nobody is there to press Stop. With or without a limit, a turn that repeats the same call with the same result four times stops and summarizes), `--handoff on|off` (let a stuck turn carry on once with a bigger installed model that fits in memory; follows Settings › Agent & Tools, which is off by default, see [handoff.md](adaptive-harness/handoff.md)), `--no-tools`, `--no-mcp`, `--timeout SECS`, `--image PATH` (or `-i`, repeatable, up to 8), and `--file PATH` (or `-f`, repeatable, up to 10).

`--image` attaches a PNG, JPEG, GIF or WebP file of up to 20 MB to the prompt. The model must support vision: Ollama models that list `vision` among their capabilities, models whose names mark them as vision models (llava, llama3.2-vision, gemma3 from 4B up, qwen2.5vl and others), or any model you marked with "This model can see" in the app's composer. A model without vision support fails the run with exit code 1 and a message that says why; the image is never sent.

`--file` attaches a PDF, text or code file. The model reads the file's text, placed ahead of the prompt in a `<file name="…">` block; a PDF is read page by page. Files over 32 MB, binary files and PDFs with no text (scanned pages) fail the run with exit code 1. Text past 200,000 characters is cut, and the model is told so.

`probes` and `lab` take `--save-card` to save the result as an experiment card.

## Running commands in the app

While a command works, the app lists it under Running now (⇧⌘A) and on Activity, marked "from Terminal", with its step, progress and model. Most can be stopped there. **See all in Roost** on Running now opens Roost, and **All activity** there is the full list. Both must use the same data folder. Each command keeps a small file in `<data folder>/activity/` while it runs; if it is killed, the app notices and removes the file.

## Terminal art

`art [logo|banner|compact|dawn|night|dreaming|tree|path|lantern|fields|windmill|dusk|window|harbor|gate]` prints the Outrein mark and wordmark, or an ASCII take on one of the app's engraved plates, empty-state vignettes and home-screen greeting plates. It is the one command that prints no JSON. Without a piece it prints them all. `--ascii` keeps to plain ASCII and `--width N` fits N columns (plates crop from both sides; `logo` picks the big banner, the compact lockup or one line).

Elsewhere art never touches stdout's JSON. `outrein --help` shows the logo above the help when stdout is a terminal, `sleep` shows the dreaming plate and `goal` the path vignette on stderr when stderr is a terminal, so pipes, CI logs and `--jsonl` readers see nothing new.

Colour is the brand green, 24-bit when `COLORTERM` says so and 256-colour otherwise. `NO_COLOR` (any non-empty value) turns it off, and `CLICOLOR_FORCE` or `FORCE_COLOR` turn it on without a terminal. The block-glyph logo needs a UTF-8 locale (`LANG`, `LC_CTYPE` or `LC_ALL`); without one, or with `OUTREIN_ASCII=1`, the plain-ASCII outline takes its place. The art lives in `src-tauri/src/art/*.txt`.

Global options: `--jsonl`, `--pretty`, and `--data-dir DIR` (or `OUTREIN_DATA_DIR`) to use another data folder, for example a throwaway one in CI. That moves the whole store, database included. To keep models on another disk while the database stays put, use **Settings › Models › Models location**; the `outrein` command reads the same setting.

## Sleep Phase 0

`sleep --dry-run` runs the first stages of a Sleep night from the [PRD](prd-sleep-mode.md) and prints a report. It changes no memory, wiki or chat; the only thing it saves is a one-line summary of the last run under the `sleep.last_dry_run` setting.

1. **Settle**: reads chats updated in the last `--days N` (7 by default) or since `--since DATE`, newest first. Every message, title and memory goes through a secret scrubber (API keys, tokens, private keys, passwords in URLs) before any prompt.
2. **Sort**: one digest per chat (long chats in chunks sized to the model's window): a summary and items, each a fact, decision, preference, procedure or question, scoped personal, project or chat, and citing the messages it came from.
3. **Consolidate**: personal items against saved memories (add, update, merge, retire), and project items per project as wiki page proposals.
4. **Verify**: a short call per proposal checks the claim against the real text of the messages it cites. Unsupported proposals are dropped and listed under `dropped` with the reason.

Options: `--model`/`-m`, `--verify-model M` (a second, often smaller, model for step 4), `--digest-model M` (a smaller, faster model that reads the chats; consolidate and verify still use `-m`), `--embed-model M` (an Ollama embedding model that folds repeated items and matches facts it already knows; none unless given), `--incremental` (read only messages added since the last real night), `--no-verify`, `--project NAME` (repeatable), `--max-chats N`, `--max-minutes N` (the report then says `stoppedEarly`), `--no-scratch` (leave out chats with no folder and no project), `--window N`, and `--from FILE` to read chats, memories and projects from a JSON file instead of the database. The sleep bench uses that: `node bench/sleep/run.mjs --bin path/to/outrein -m ollama::qwen4:latest`.

### A real night

Without `--dry-run`, `sleep` runs the night the app runs from Go to Sleep, and records it in the Dream Journal. It starts from the last night that finished (or `--since DATE`; the first night reads the last 7 days), keeps going when the Mac is on battery, and doesn't wait for running chats. It takes `-m`, `--since`, `--project`, `--max-minutes`, `--verify-model`, `--digest-model` and `--embed-model` (a model name, or `off`; by default the Sleep setting, or an installed nomic-embed-text); the other tuning options are for dry runs only. A real night is incremental: each chat is read from where the last night stopped, and a chat with nothing new costs nothing. A real night writes no memory: the memory changes it finds wait for Morning review in the app. Project facts go straight into a project's wiki only if that wiki is on, and each night can be undone per project from the journal.

## Permissions without a person

Nobody is there to answer an approval card, so:

1. Checks run in the same order as in the app. First the profile's tool allow-list, then pre-tool hooks, then command rules, then the tool's own setting. When a hook and a rule both decide, the stricter one wins.
2. Anything that ends up Deny is refused.
3. Anything that ends up Ask follows `--ask`. The default, `deny`, refuses the call and tells the model to finish another way. `--ask allow` runs it.
4. Edits staged for review (`--review on`, or a profile that turns review on) follow `--edits`. The default, `reject`, leaves the workspace as it was. `--edits apply` writes them.
5. With plan mode on, the plan is approved as the model wrote it.

Each refusal shows up as a `notice` event and as a `permission` step in the run's trace. In the result, the tool call has `"refused": true`.

## Output (schema 1)

Without `--jsonl`, stdout gets one JSON object when the command ends:

```json
{"type":"result","schema":1,"command":"run","ok":true,"result":{ ... }}
```

With `--jsonl`, every event the app's UI would receive is printed as a line first, then the same result object as the last line:

```json
{"type":"event","schema":1,"command":"probes","event":{"event":"probeFinished","data":{ ... }}}
```

The `event` field is exactly what the app's own UI receives for that command (chat events for `run`, probe events for `probes`, Lab events for `lab`). On failure the result is `{"type":"result","ok":false,"error":"..."}`.

`run` returns `conversationId`, `model`, `answer` (the last reply), `toolCalls` (`name`, `ok`, `refused`), `traceId`, `tokensPerSecond`, `timedOut`, `usage` (`modelSteps`, `promptTokens` and `replyTokens` over every model step, subagents included), `seconds`, and, when the turn stopped without an answer, `stepLimit` (tool steps used) and `looping` (true when the loop guard stopped it) with `stuck` (why: `repeat`, `similar`, `circle`, `failing`, `malformed` or `runaway`). When a bigger model took over a stuck turn, `handoff` has `from`, `to`, `reason` and `traceId`, and `model` is the bigger one. [The bench](bench.md) is built on these. `probes` returns the probe `session` and the saved `card` if any; `lab` returns the `experiment` and `card`; `card rerun` returns the saved `card`, the `fresh` scores and their `comparison`. A `probes` or `lab` run that someone stopped, with Control-C or in the app, saves nothing (a stopped `lab --rerun` keeps the earlier results) and exits 0 with `"cancelled": true`.

## Exit codes and gates

| Code | Means |
| --- | --- |
| 0 | Done |
| 1 | Error (the result says why) |
| 2 | Bad arguments |
| 3 | A gate failed |

Gates make a regression fail a CI job:

- `probes --min-pass-rate 0.8` fails when under 80% of results pass. The result carries `"gate": {"passed": false, "reason": "3 of 5 passed (60%), minimum 80%"}`.
- `card rerun ID --fail-on-difference` fails when any result flips between pass and fail.
- `fitness` fails unless the candidate is kept at the last tier asked for.
- `goal` fails unless the goal's check passed. The gate's reason says why it stopped: out of budget, stuck, stopped or failed.

## Examples

Re-run a card nightly and keep the result:

```sh
0 3 * * * outrein card rerun 4f1c... --fail-on-difference > ~/oh/nightly-$(date +\%F).json
```

Probe a model after `ollama pull`:

```sh
ollama pull qwen3:8b && outrein probes -m ollama::qwen3:8b --all --min-pass-rate 0.7 --save-card
```

Stream a run and keep only the reply text:

```sh
outrein --jsonl run -m ollama::qwen3:8b -w . "summarise this repo" \
  | jq -r 'select(.type=="event" and .event.event=="delta") | .event.data.text'
```

Ask a vision model about a screenshot:

```sh
outrein run -m ollama::gemma3:4b --no-tools -i ~/Desktop/error.png "What does this error dialog say?"
```

Run only the vision probes. A model without vision support gets them marked skipped, not failed:

```sh
outrein probes -m ollama::gemma3:4b -m ollama::qwen3:8b -p vision.color -p vision.count -p vision.read -p vision.shape
```

## Completion and verification

`ok: true` means the invocation returned a result. It does **not** mean the task
was accomplished or its artifacts were checked. A run result now includes:

```json
{"completion":{"execution":"finished","verification":{"status":"notRun","command":null},"reason":null}}
```

Execution is `finished`, `incomplete`, `cancelled`, or `failed`. Verification is
`notRun`, `passed`, `failed`, or `blocked`, independently of execution. `notRun` means there is no current check evidence,
either because no check ran or because later tool activity invalidated it. Only the
profile's configured verification command supplies this evidence; assistant
claims and ordinary shell calls do not. Passing a check proves only what that
command checks. Any subsequent tool result invalidates
previous verification evidence, including a failed call that could have had side effects.

An explicit model output-limit stop is incomplete. Outrein retains partial text
and token usage but does not execute tool calls from that response. Step limits,
empty replies and cancellation also cannot qualify as finished execution.

Use `run --profile NAME --require-verified ...` for automation that must gate on
finished execution **and** a passed configured check. It returns exit code 3 when
that gate fails (including when no check ran); ordinary invocation errors still
return exit code 1. Without this flag, existing invocation exit behavior remains
compatible. The JSON additions retain schema 1. JSONL includes a verification
event when a configured check runs and completion metadata on `finished`.

Chat notices show both facts. The run trace also saves the outcome as a
`completion` note, so it remains inspectable after restart.

## Per-run acceptance checks

Use `--check COMMAND` to supply a task-specific acceptance command. Unlike a
profile's post-edit check, it runs even when the model makes no edits, so it can
catch a missing artifact or validate a read-only answer. It replaces the profile
check for this run only and automatically enables the verified exit gate.

```sh
outrein run -m omlx::Qwen3-8B-4bit -w ./project --ask allow \
  --check 'npm test' --check-retries 2 \
  'Fix the failing tests without changing them.'

outrein run -m omlx::Qwen3-8B-4bit -w ./project --ask allow --no-tools \
  --check 'python3 /path/to/check_answer.py "$OUTREIN_ANSWER_FILE"' \
  'Answer the supplied question.'
```

`OUTREIN_ANSWER_FILE` contains the final answer as UTF-8 text. The path is passed
as an environment value; model text is never interpolated into shell code. The
private temporary file is deleted after the command or cancellation. Checks run
in the workspace under the existing shell permissions and command rules.
`--no-tools` disables model tool calls, not a check explicitly supplied by the caller.
The model cannot select or replace the acceptance command. Model-originated
calls to the internal `verify` tool are rejected; only Outrein invokes it.

`--check-retries` allows 0–10 repair attempts after the first failure (default 2).
Failure output is bounded and fed back so the model can correct its files or
answer. Repairs share the original model-step and repetition limits. Blocked
checks, failed checks, incomplete execution and cancellation fail the gate with
exit 3; invocation/setup errors still use exit 1. Saved profile settings do not
change. Keep important checker code outside the model's writable workspace;
a passing command is scoped evidence, not a tamper-proof correctness guarantee.
