# Built-in engine

Outrein ships llama.cpp's `llama-server` inside the app, so it can run GGUF
models with nothing else installed. Ollama, OMLX, LM Studio, MLX and other
OpenAI-compatible servers still work alongside it.

## How it runs

- The binary sits at `Outrein.app/Contents/MacOS/llama-server` (a Tauri
  sidecar, signed and notarized with the app). It is universal: Metal on Apple
  silicon, CPU with Accelerate on Intel.
- It runs in llama.cpp's **router mode** over one folder,
  `~/Library/Application Support/com.outrein.app/llm/models/` by default, or
  `llm/models/` under the folder chosen in **Settings › Models › Models location**.
  The router holds
  no model itself; the first request for a model loads it, and with
  `--models-max 1` switching models unloads the last one. A loaded model
  sleeps after ten idle minutes. Talk with Pip's small voice model uses a
  second engine of its own, the same way the natural voice does, so it can
  stay loaded beside the chat model. See [talk.md](talk.md).
- It listens on `127.0.0.1` on a free port, with a random API key kept in
  `llm/api-key`. Outrein talks to it with the same OpenAI client it uses for
  LM Studio or OMLX, so tools, streaming and the token lens behave the same.
- The context window follows this Mac's memory: 8K up to 16 GB, 16K up to
  32 GB, 32K above.
- Earlier chats stay in memory so that going back to one is instant, but only
  up to an eighth of this Mac's memory, and not at all on 8 GB. llama-server's
  own limit is 8 GB on any Mac.
- It starts when something first asks for its models, and stops when the app
  (or a headless `outrein` command) quits. A router that a crash left behind
  is stopped on the next start. Two crashes in ten minutes stop automatic
  restarts; Settings › Models has Restart and Show log.
- When graphics memory runs out, llama.cpp answers "Compute error." to every
  request until the model is loaded again. Outrein stops the router, starts a
  fresh one and sends the request once more if none of the reply had arrived.

## Where models live

By default the engine reads `llm/models/` in the app data folder. **Settings ›
Models › Models location** can move Outrein's own weights to another folder,
such as an external disk: GGUF files, lookup tables (`llm/tables/`), Pip's
voice, listening models and image-model weights. The database, settings, engine
logs and the image engine's Python runtime stay in the app data folder.
`OUTREIN_DATA_DIR` still moves the whole store, database included.

If the chosen folder isn't there (the drive is unplugged), Outrein says where
models are expected. It does not download into the default folder. Plug the
drive back in, choose another folder, or go back to the default.

A folder that already has models keeps them: the same file isn't copied twice,
and a different file with the same name stops the move before it starts. When you
remove the old copies, only files the new folder also has are deleted.

## Models

The first run (`docs/first-run.md`) and Settings › Models suggest a model for this Mac's memory (from `src-tauri/llama/recommended.json`, where every model has passed a test on this engine; see
[starter-models.md](starter-models.md)). The first run downloads it with `engine_download`
(`src-tauri/src/llamamodels.rs`): the files are pinned to the revision the Hub
lists, resumed with Range requests, checked against the Hub's SHA-256, and
staged in `models/.downloads/<name>/` until all are good. One file becomes
`models/<name>.gguf`; a model with a vision projector or several shards becomes
`models/<name>/`. The engine restarts afterwards so the router sees it.

Models offers the same download for any Hugging Face GGUF repo,
through the version picker on its page (`src/discover/VersionPicker.tsx`).
`src/ui/engineGguf.ts` turns the file into a request: every shard of a split
model, plus the repo's `mmproj` (F16 first) for vision.

The router names a model after its file: `Qwen3-8B-Q4_K_M.gguf` becomes
`engine::Qwen3-8B-Q4_K_M`. Split and vision models live in a folder of their
own (`<name>/…-00001-of-0000N.gguf`, `<name>/mmproj-*.gguf`). Settings ›
Models › Built-in engine › Add GGUF file… links a file you already have into
the folder; Delete removes it.

## Deleting models

Models › On this Mac and Settings › Models delete a model by its key
(`src-tauri/src/modelstore.rs`, `src/discover/DeleteModel.tsx`). Outrein deletes
the engine's own files, and asks Ollama to delete Ollama's (`DELETE /api/delete`,
after unloading the model). Other apps' files are left alone.

`model_removal` runs first and changes nothing. It counts the names each file has
on the disk, so a model linked from Ollama or LM Studio, or a blob two Ollama tags
share, isn't promised as free space. It also says which assistants and projects
name the model, and why it can't go now: deleting one of the engine's models
restarts the engine, so any chat on the engine holds it back.

`downloaded_extras` lists the rest: `.downloads/` leftovers, lookup tables, image
models and the listening models. A table can't be deleted while a model needs it.

## Building it

`npm run engine:build` (that is, `scripts/build-llama-server.sh`) fetches the
llama.cpp release pinned in `src-tauri/llama/VERSION`, checks its commit, and
builds a static `llama-server` (no OpenSSL or Homebrew libraries) into
`src-tauri/binaries/`. It needs git, CMake and Xcode's command line tools.

- `native`: this Mac only, for `npm run tauri dev`.
- `universal`: arm64 and x86_64 joined with `lipo`; the release workflow runs this.
- `host`: any OS, for tests (CI runs it on Linux).

Without a build, `build.rs` puts a small stand-in script there so the crate
compiles and tests everywhere; the app then says the engine isn't included.
The release workflow refuses to ship the stand-in.

`npm run voices:build` (`scripts/build-voices.sh`, same modes) does the same for
`outrein-voices`, the program that tells speakers apart on a call.

To bump llama.cpp, change both lines of `src-tauri/llama/VERSION`, then run
`scripts/engine-architectures.sh`, which lists the model architectures that
release loads. The scan of models already on the Mac reads that list, and a test
fails when the two disagree.

## Tests

`cargo test` runs the engine against a real model when it has one:

```sh
scripts/build-llama-server.sh host
python3 scripts/tiny-gguf.py src-tauri/target/llama/src-<tag> /tmp/tiny.gguf
OUTREIN_LLAMA_SERVER=$PWD/src-tauri/binaries/llama-server-<triple> \
OUTREIN_TEST_GGUF=/tmp/tiny.gguf cargo test --manifest-path src-tauri/Cargo.toml llamaengine
```

`tiny-gguf.py` writes a half-megabyte random-weight model: it answers with
noise, which is enough to prove the engine starts, lists, serves, refuses a
request without its key, and stops every process it started. Linux CI and the
macOS checks do this on each run.
