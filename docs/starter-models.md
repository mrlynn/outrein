# Recommended models

The first run and Settings › Models offer a few models by name. A new person trusts that offer, so a model is only on the list once it has passed the starter gate on the engine Outrein ships.

The list is `src-tauri/llama/recommended.json`. The first run (`src-tauri/src/recommended.rs`, `firstrun.rs`) and the app (`src/ui/recommend.ts`) both read it.

## The gate

`src-tauri/kits/starter.toml` holds 12 things a new person asks in the first hour: say hello, write a note, explain something, make a file, make a web page, read a file, change one value in a file, find a password in some notes, add up spending. Each is tried five times with different names and numbers, through the same agent loop, tools and prompt a chat gets. The jobs that start without files run in a chat with no folder chosen, because that is what a new person's first chat is, and its prompt is different. The checks are automatic, as in the [job kits](kits.md).

To pass, a model needs:

- 60 tries, with at least 90% passed;
- no job that fails more than once;
- the llama.cpp release in `src-tauri/llama/VERSION`;
- a context window no larger than the smallest Mac it is offered to would get.

A test in `recommended.rs` holds the list to this. So it fails, and asks for a new run, when someone adds a model, bumps llama.cpp or changes the gate.

Why five tries: with three, Qwen3.5 4B passed 36 of 36, then failed the note job 2 times in 8 on the next run.

Passing says a model is dependable at easy things. It doesn't say it is clever: the job kits do that.

## What has run

On an M4 Pro with 48 GB, with the settings of the smallest Mac each is offered to, on llama.cpp b13581:

| Model | Passed | Middle time per try | Peak memory | Offered |
| --- | --- | --- | --- | --- |
| Qwen3.5 4B | 60 of 60 | 10 s | 3.6 GB | first, on every Mac |
| Qwen3.5 9B | 60 of 60 | 18 s | 8.3 GB | as another choice, from 16 GB |
| Gemma 4 12B | 59 of 60 | 26 s | 14.3 GB | as another choice, from 24 GB |
| gpt-oss 20B | 58 of 60 | 6.5 s | 15.4 GB | no |

Read the answers as well as the score, because the checks miss things:

- gpt-oss 20B failed the short note twice, for "Thursday" where the check wants "Thursdays". That is fine for a reader. But two of its wifi passwords had a non-breaking hyphen, which looks right and is refused when pasted. With both checks put right it would still fail.
- Two of Qwen3.5 9B's passes were wrong: a to-do page that never shows its tasks, and a wrong date added to a right answer. That makes 58 of 60, still a pass.

The next version of the gate should allow the single day, refuse a changed hyphen, and notice a page that can't show its tasks. Every model then needs a new run.

## Adding a model, or renewing a proof

1. Add the model to `recommended.json` with `"proof": null`.
2. On an Apple silicon Mac, put its GGUF in a clean data folder and run the gate with a small Mac's context window and chat cache (0 for 8 GB, else an eighth of its memory in MiB). Quit other apps that run models first.

   ```sh
   mkdir -p /tmp/gate/llm/models
   ln ~/Downloads/Qwen3.5-9B-Q4_K_M.gguf /tmp/gate/llm/models/
   OUTREIN_ENGINE_CONTEXT=8192 OUTREIN_ENGINE_CACHE=0 outrein --data-dir /tmp/gate kits run \
     -m engine::Qwen3.5-9B-Q4_K_M -k starter --repeats 5 --out /tmp/gate/results
   ```

3. Write the proof into the list, then run the tests. A model with a vision file needs that file in the same folder:

   ```sh
   node scripts/prove-starter.mjs /tmp/gate/results/results.json ~/Downloads/Qwen3.5-9B-Q4_K_M.gguf
   ```

`node scripts/check-gguf-picks.mjs` checks that Hugging Face still serves the file that passed.
