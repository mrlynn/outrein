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

## Adding a model, or renewing a proof

1. Add the model to `recommended.json` with `"proof": null`.
2. On an Apple silicon Mac, put its GGUF in a clean data folder and run the gate with a small Mac's context window and chat cache (0 for 8 GB, else an eighth of its memory in MiB). Quit other apps that run models first.

   ```sh
   mkdir -p /tmp/gate/llm/models
   ln ~/Downloads/Qwen3.5-9B-Q4_K_M.gguf /tmp/gate/llm/models/
   OUTREIN_ENGINE_CONTEXT=8192 OUTREIN_ENGINE_CACHE=0 outrein --data-dir /tmp/gate kits run \
     -m engine::Qwen3.5-9B-Q4_K_M -k starter --repeats 5 --out /tmp/gate/results
   ```

3. Write the proof into the list, then run the tests:

   ```sh
   node scripts/prove-starter.mjs /tmp/gate/results/results.json ~/Downloads/Qwen3.5-9B-Q4_K_M.gguf
   ```

`node scripts/check-gguf-picks.mjs` checks that Hugging Face still serves the file that passed.
