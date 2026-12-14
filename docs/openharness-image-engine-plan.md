# OpenHarness: a built-in image engine (create and edit images on the Mac)

*Implementation plan. Plan only: no code changed, no PR opened. Written 2026-12-13 against `mrlynn/openharness` `main` (read through the GitHub connector). External facts were checked on the same day and carry a source link; anything not verified is marked **(est.)** or **(to verify)**.*

---

## 0. The recommendation in one screen

| | |
|---|---|
| **Problem** | Ollama removed its experimental image generation in 0.32.6 (release notes: "temporarily removed") [[S7]](#sources). `image_generate` against `localhost:11434` returns 404. Draw Things and ComfyUI work, but both mean installing and driving another app. |
| **Proposal** | A new **Built-in** image provider. OpenHarness installs and supervises a small local image helper built on **mflux** (MLX-native FLUX.2 / Z-Image / Qwen-Image on Apple silicon). Michael never installs Python, picks a port, or touches a terminal. |
| **Engine choice** | OpenHarness's own ~250-line Python server on top of the mflux Python API, in a private `uv`-managed environment. Not `mlx-openai-server`, not candle (reasons in §2). |
| **Default model** | **FLUX.2 Klein 4B** (Apache-2.0): one ~4.6 GB download (q4) that both creates *and* edits images, and it is the fastest model I found timings for. |
| **Delivery** | **PR A**: engine, model manager, Built-in provider, tool gating. **PR B**: editing (Built-in plus OpenAI-compatible `/v1/images/edits`). Optional **PR C**: the learning features (image bake-off, probe pack). |
| **Hard limits** | Apple silicon and **macOS 14+** only (MLX requires it [[S8]](#sources); OpenHarness's own floor is macOS 13 and CI also builds Intel). Python is a hidden dependency, about 0.5 to 1.5 GB on disk **(est.)**. |

Already on `main` (commit [7fddeba](https://github.com/mrlynn/openharness/commit/7fddeba8f7dc913746fecf02b6c3710e8ab452cf), 2026-12-13): the clear "Ollama removed image generation" error, `[setup]` / `[unreachable]` error markers, and a **Check** button in Settings → Images. So the "clearer Ollama-removed error and connection test" are **not new work**. PR A only extends them to the Built-in provider (see §6).

---

## 1. Goal, non-goals, current state

### Goals
1. `image_generate` and `image_edit` work out of the box on an Apple-silicon Mac with **no ComfyUI, no Draw Things, no Ollama image support**.
2. Setup is one screen: *Set up* → progress → *Ready*. Models are downloaded, listed and deleted in-app.
3. The agent only sees image tools that will actually work, and gets plain errors when they don't.
4. Image models become something you can **compare and learn from** (time, peak memory, settings), in keeping with OpenHarness's purpose.

### Non-goals
- No Intel Mac, Windows or Linux support for Built-in (the other providers keep working there).
- No removal of the OpenAI-compatible, Draw Things or ComfyUI providers. Built-in sits beside them.
- No video, upscaling, ControlNet, LoRA training or LoRA UI in v1. mflux has them [[S1]](#sources); we don't expose them yet.
- No hidden network use beyond: Hugging Face (model files), GitHub releases (`uv`), PyPI (Python packages). All shown to the user before they start.
- No change to `transform_image` (resize/crop/annotate), which needs no model.

### Current state (what the code does today)
- `src-tauri/src/imagegen.rs` (≈49 KB). Tools `image_generate` and `image_edit` (`GENERATE_TOOL`, `EDIT_TOOL`). Settings are `ImageGenSettings` stored under the `image_gen` key; `provider` is a free string validated in `save()` against `off | openai | drawthings | comfyui`. `can_generate()` / `can_edit()` look **only at settings** (and return false whenever `url` is empty). `tool_defs()` builds the two tool schemas from them. `run()` dispatches to `openai()`, `drawthings()`, `comfyui()`, then saves the bytes under `images/` (`destination()`) and returns an `Outcome` (`Outcome::fail` for errors, `json_or_error` for HTTP errors). `openai()` refuses edits ("can only make new images"), and `can_edit()` is false for it.
- `agent.rs`: tool defs are added per turn at ~L528 (`imagegen::tool_defs(&gen_settings)`), the tool runs at ~L2192 (`imagegen::Env { http, settings, workspace, data_dir, latest_image }`), and `image_note()` (~L331) tells the model whether `image_generate` exists.
- `lib.rs`: commands `get_image_gen`, `set_image_gen`, `check_image_gen`; `AppState` holds `db`, `http`, `data_dir` (the app-data folder). The app currently ends with `.run(tauri::generate_context!())` and has no exit hook.
- `src/components/ImageGenSection.tsx` is Settings → Images. It re-implements `offeredTools()` on the client, and has a provider `<Select>`, a **Check** button, and the vision "review" switch. `ToolCallCard.tsx` labels the tools "Make image" / "Edit image" and finds the saved path with `/^Saved (\S+?\.(png|jpe?g|webp|gif))/`. `transform_image` lives in `imageops.rs`.
- Long-running work already streams to the UI over Tauri `Channel<…>` (`pull_model` → `PullEvent::Progress/Finished`). Downloads, probes, Lab and bake-off all use that pattern, so the model downloader reuses it.
- Dependencies already present: `reqwest` with `stream` and **`multipart`**, `tokio` with `process`, `sha2`, `futures-util`, `image`. **No new Rust crate is needed.**
- CI (`.github/workflows/ci.yml`) is a single `macos-latest` job: `npm run build`, `npm test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. The release workflow also builds `x86_64-apple-darwin` and ships ad-hoc signed unless Apple secrets are set.

---

## 2. Engine choice (researched)

### What mflux is today [[S1]](#sources) [[S2]](#sources)
- MIT-licensed, "MLX native implementations of state-of-the-art generative image models". PyPI shows **v0.24.0**; requires Python ≥ 3.11. The project moved to the `mflux-community` GitHub org in Aug 2026.
- Models in its table include Z-Image (6B), FLUX.2 Klein (4B and 9B), FLUX 3 Image Klein, Qwen Image (20B), Qwen Image 2.1 (7.1B), FLUX.1 (legacy; "Kontext" edits), Krea 2, FIBO 2 and more. **Editing**: FLUX.2 "image-conditioned editing with one or more reference images" (`Flux2KleinEdit`) [[S3]](#sources), Qwen-Image(-Edit), FLUX.1 Kontext.
- **Python API** (documented): `ZImageTurbo(quantize=8).generate_image(prompt, seed, num_inference_steps, width, height)`; `Flux2Klein(...)`; `Flux2KleinEdit(...).generate_image(seed, prompt, image_paths=[…], num_inference_steps)` [[S3]](#sources). `model_path=` accepts a **local folder** that matches the repo layout [[S2]](#sources). CLI entry points exist too (`mflux-generate-flux2`, `mflux-generate-flux2-edit`).
- **Quantization** 3/4/5/6/8-bit, with ready-made repos `mflux-community/<model>-mflux-q<N>`. With no flag the CLI picks by RAM: q3 under 16 GB, q4 from 16 GB, q6 from 24 GB, q8 from 36 GB, bf16 from 64 GB [[S2]](#sources). We reuse that rule.
- **Memory controls**: `--low-ram`, `--mlx-cache-limit-gb`, `--ssd-stream` (for Macs with less RAM than the model), and a SIGTERM stop at a step boundary in the CLIs [[S2]](#sources). MLX exposes `get_peak_memory()` and `reset_peak_memory()` [[S8]](#sources), which is how we record peak memory per image.
- **Speed (the only numbers published, M1 Max 64 GB, 1024×1024, without the step cache)** [[S2]](#sources): FLUX.2 Klein 4B q4 **6.8 s/step** (4 steps ≈ 27 s plus load); Z-Image Turbo q4 **10.7 s/step** (9 steps ≈ 96 s); Klein 9B unquantized 11.6 s/step. Newer chips are faster (the same README reports M2 Ultra and M4 Max runs) but I found no absolute timings for them. Treat all other speeds as **(est.)** until measured in-app.
- **Heads-up on dependencies**: PyPI lists `mlx==0.32.2`, **`torch ≥ 2.13`**, `transformers ≥ 5.5`, `opencv-python`, `matplotlib`, `numpy`, `pillow` and more [[S1]](#sources). That is why the environment is large.

### How to run it: three ways compared

| | **A. Own tiny server on mflux** (recommended) | **B. `mlx-openai-server`** | **C. Bare CLI per image** |
|---|---|---|---|
| What it is | ~250 lines of stdlib-only Python we ship, importing `mflux` | Community server with `POST /v1/images/generations` and `/v1/images/edits` [[S5]](#sources) | Spawn `mflux-generate-flux2` for each call |
| Model switching | Load/unload in-process on request | One `--model-path` per process; switching means a restart [[S5]](#sources) | Reload weights every image (seconds of load per call) |
| Newest models | Whatever the pinned mflux supports | v1.8.1 pins `mflux >=0.17.4,<0.18` and exposes a fixed list: generation `flux-schnell/dev/krea-dev, flux2-klein-4b/9b, qwen-image, z-image-turbo, fibo`; editing `flux-kontext-dev, flux2-klein-edit-4b/9b, qwen-image-edit` [[S5]](#sources). mflux itself is at 0.24 | Same as A |
| Install weight | mflux + MLX stack | Same, **plus** `mlx-lm`, `mlx-vlm`, `mlx-whisper`, `librosa`, `av`, `torchvision`, `outlines` … and Python <3.13 [[S5]](#sources) | Same as A |
| What we need and it lacks | — | Per-step progress, peak memory, cancel, model load/unload API, idle exit, parent-death guard | Progress, warm model |
| Control / fit with the learning angle | Full: we choose the response (time, seed, steps, peak MB) | Fixed OpenAI shape | — |
| Risk | We own a small server | Third-party release cadence (v1.8.1; ~900 downloads last month on PyPI) | Slow |

**Decision: A.** It is the only option that gives us per-step progress, peak-memory numbers, in-process model swap and idle unload. It also keeps the Python layer small and under our version pin. B stays valuable as a *user-supplied* backend: PR B makes the existing OpenAI-compatible provider speak `/images/edits`, so anyone running `mlx-openai-server` (or LocalAI) gets editing without Built-in.

### Candle (Rust + Metal): the considered alternative

| | **mflux (MLX, Python)** | **candle (Rust, Metal)** | **Core ML (`ml-stable-diffusion`)** |
|---|---|---|---|
| Ships inside the app, no Python | No (hidden `uv` env) | **Yes** | Yes via Swift package, or Python converter |
| Models available | FLUX.2 Klein, Z-Image, Qwen-Image(-Edit), FLUX.1, Krea 2, … [[S1]](#sources) | README lists Stable Diffusion 1.5/2.1/XL/Turbo, Wuerstchen; a FLUX example whose documented command uses `--features cuda` [[S10]](#sources). I found **no** Z-Image, Qwen-Image or FLUX.2 | Stable Diffusion family; README benchmarks date from Aug 2023; I saw no FLUX/Z-Image/Qwen mention [[S11]](#sources) |
| Editing | Yes (Klein edit, Qwen edit, Kontext) | Not found | Not found |
| Metal maturity for these models | First-class (MLX) | Open issue: FLUX on Metal failed with "Function 'cast_bf16_f32' does not exist" (#2406, opened 2024, still open when checked) [[S10]](#sources) | Mature for SD, needs model conversion |
| Quantized ready-made weights | Yes (`mflux-community`) | Would need our own conversion work **(est.: weeks)** | Conversion per model |
| Build cost to us | Small (supervise a process) | **Large**: port or integrate model code, text encoders, schedulers, tokenizers; keep up with each new model | Large; Swift bridging in a Tauri app |
| Verdict | **Use** | Revisit in a year if candle gains FLUX.2/Z-Image on Metal | Skip |

Short version: candle's upside is "one binary"; its cost is that OpenHarness would become an image-model maintainer. The point of this feature is to **use the best current models**, and today those live in MLX.

---

## 3. Architecture

### 3.1 Pieces

~~~
Settings → Images (React)            Rust (Tauri)                         Helper (Python, 127.0.0.1)
┌───────────────────────┐   invoke   ┌────────────────────────────┐ HTTP  ┌──────────────────────┐
│ ImageEngineSection    │──────────▶│ imageengine.rs  supervisor │──────▶│ engine/server.py     │
│ model cards, progress │◀──Channel──│ imagemodels.rs  downloader │       │  mflux (MLX, Metal)  │
└───────────────────────┘            │ imagegen.rs  provider      │       └──────────────────────┘
                                     └────────────────────────────┘
        agent.rs ── image_generate / image_edit ──▶ imagegen::run ──▶ provider "builtin" ──▶ engine
~~~

Files on disk, under the existing app-data folder (`app.path().app_data_dir()`, i.e. `dev.openharness.app`):

~~~
engine/
  bin/uv                  # pinned uv, SHA-256 checked
  python/                 # uv-managed CPython        (UV_PYTHON_INSTALL_DIR)
  cache/                  # uv cache                  (UV_CACHE_DIR)
  venv/                   # mflux + deps, pinned
  server.py               # written from include_str!, versioned by PROTOCOL
  models/<model-id>/      # one folder per model, repo layout (transformer/, text_encoder/, vae/, tokenizer/)
  out/                    # scratch results, swept after use
  logs/engine.log(.1,.2)  # rotating, 5 MB each
  ready.json              # {protocol, mflux, python, smokeTestedAt}
~~~

Everything lives in one folder, so **"Remove engine" is one delete** and nothing touches the system Python or Homebrew.

### 3.2 Installing the engine ("Set up")
1. **Check the Mac**: `aarch64` and macOS ≥ 14 (`sw_vers`). Otherwise Built-in shows an explanation instead of the Set up button. This is a **runtime** check, not `#[cfg]`, so the code compiles identically on every target and CI (macOS only) exercises it.
2. **Get `uv`**: download the pinned `uv-aarch64-apple-darwin.tar.gz` (14.3 MB at 0.13.15) from the uv GitHub release and verify the published `.sha256` (pinned in code) [[S9]](#sources). Chosen over a Tauri sidecar (`externalBin`) [[S12]](#sources) because a sidecar needs a per-target-triple binary and CI also builds Intel, where the engine is unsupported.
3. **Python**: `uv python install 3.12 --managed-python` with `UV_PYTHON_INSTALL_DIR` and `UV_CACHE_DIR` pointed into `engine/` (uv installs CPython builds from Astral's `python-build-standalone`) [[S9]](#sources). 3.12 is our choice; mflux needs ≥ 3.11.
4. **Packages**: `uv pip install` into `engine/venv` from a pinned list: `mflux==<latest verified, 0.24.0 today>` (its dependencies resolve transitively). Pins live in one Rust const + `engine/requirements.txt` so upgrades are a one-line PR.
5. **Write `server.py`**, then **smoke-test**: start it, `GET /health`, import mflux, report versions, stop. Only then write `ready.json`. A half-finished install never looks "ready".
6. Progress goes to the UI as steps ("Downloading uv", "Installing Python", "Installing image libraries", "Checking it works") with the byte-level bar where uv reports it. All steps are resumable: re-running Set up continues.

### 3.3 The helper process (lifecycle)
**Spawn**: `tokio::process::Command` (the `process` feature is already enabled). Env: a random per-launch **bearer token** (env var, never argv, so it isn't visible in `ps`), `HF_HOME` inside `engine/`, `HF_HUB_OFFLINE=1` (all weights come from our downloader, so the helper never reaches the network by surprise), and the app PID.

**Port**: the helper binds `127.0.0.1:0` and prints one JSON line `{"event":"listening","port":N,"protocol":1}` to stdout. The supervisor reads it. This avoids the find-a-free-port race and any fixed port that could collide with Ollama (11434), Draw Things (7860) or ComfyUI (8188). Loopback only; every request needs the bearer token.

**State machine** (`EngineState`, held in `AppState` behind a mutex, exposed by an `image_engine_status` command and a `Channel` event stream):

~~~
Unsupported ─ (not Apple silicon / macOS < 14)
NotInstalled → Installing(step, pct) → Stopped ⇄ Starting → Idle(model) → Busy(job)
                                          ▲                      │
                                          └──── Crashed(reason) ◀┘   (auto-restart once, see below)
~~~

**Start on demand.** `image_generate` on a `Stopped` engine starts it, waits for `/health` (poll every 250 ms, give up after 120 s **(est.** for first model load; tune after measuring**)**), and loads the chosen model. The tool card shows "Loading FLUX.2 Klein 4B…" instead of a silent wait.

**Health and crash recovery**
- Supervisor watches `child.wait()`. An unexpected exit marks `Crashed(reason)` with the last 20 log lines. The next tool call restarts it **once**; two crashes within 10 minutes stop auto-restart and surface "The image engine keeps stopping. Show log".
- Out-of-memory is a first-class case: the helper answers HTTP 507 with `{"error":"oom","needGb":…}`; the tool returns a `[setup]` error suggesting a smaller model or lower resolution.
- Every request has a timeout (the existing `TIMEOUT` = 600 s). Cancel = `POST /cancel`, falling back to SIGTERM then kill. mflux's CLIs stop at a step boundary on SIGTERM [[S2]](#sources); whether the in-process path can do the same is **(to verify)** in the spike.

**Idle unload to free memory.** Setting "Free memory when idle" (default **10 min**, options 2/10/30/Never). On expiry the supervisor sends `POST /shutdown`, the process exits and all weights are released. The next call pays load time again (shown in the UI). Rationale: simple and certain beats a half-unloaded process that keeps Metal buffers around. If measurement shows import time dominates, split into "unload model at 5 min, exit process at 30" later.

**Never orphan the helper.** (1) A Tauri exit hook kills the child (`App::run` callback with `RunEvent::Exit`; replaces the bare `.run(generate_context!())` at the end of `lib.rs`; exact API **to confirm** while implementing). (2) The helper also polls its parent PID every 2 s and exits if the app is gone (covers crashes and force-quit). Both are tested.

**Logs**: helper stdout/stderr go to `engine/logs/engine.log` (rotated, 5 MB × 3). Settings has **Show log** (opens in Finder/Console via the existing opener plugin). Logs never contain prompts unless a debug switch is on, because prompts can be private.

### 3.4 The helper's tiny API (private contract, versioned by `protocol`)
| Route | Purpose |
|---|---|
| `GET /health` | `{ok, protocol, mflux, mlx, loaded: {id, quantize}|null, busy}` |
| `POST /load` | `{modelId, path, family, quantize}`; unloads the previous model first |
| `POST /generate` | `{prompt, width, height, steps, seed, negative?}` → NDJSON stream: `{"event":"step","i":3,"n":4}` … then `{"event":"done","path":"out/ab12.png","seed":42,"steps":4,"seconds":27.1,"loadSeconds":6.2,"peakBytes":7612345678}` |
| `POST /edit` (PR B) | same plus `{imagePath, strength?}` |
| `POST /cancel`, `POST /unload`, `POST /shutdown` | housekeeping |

Results are written to `engine/out/` and referenced by path (no multi-MB base64 over loopback); Rust reads, validates (`vision::sniff_mime`), copies into the workspace `images/` folder via the existing `destination()`, then deletes the scratch file. Peak memory is `mx.get_peak_memory()` after `mx.reset_peak_memory()` at the start of each job [[S8]](#sources). One job at a time (a lock in the server); a second request gets 409 "busy" and the supervisor queues it.

### 3.5 Fit with the `image_gen` provider enum
- Add provider **`builtin`**. In `imagegen.rs`: extend the `save()` whitelist, `label()` ("the built-in image engine"), `run()`'s `match`, and `check()`.
- `can_generate()`/`can_edit()` currently return false when `url` is empty. Restructure so the `builtin` arm does not need a URL.
- New settings fields (all `#[serde(default)]`, so old saved settings still load): `engineModel` (catalog id), `idleMinutes`, and `steps` is reused (0 = model default). In PR B: `editModel` for the OpenAI-compatible provider.
- `tool_defs()` is a pure function of settings today. It gains a second argument, an `EngineReadiness { installed, model_present }` computed cheaply from disk markers (`ready.json` plus a `complete` marker in the model folder). It never starts the engine, so building the tool list each turn stays fast. See §5.
- `Env` gains a handle to the supervisor (`engine: &ImageEngine`).
- Client-side `offeredTools()` in `ImageGenSection.tsx` duplicates this logic. Replace it with the backend's answer (`image_engine_status` / the `saveImageGen` result) so the two can't drift.
- Provider picker order: **Built-in (this Mac)** first with a "Recommended" caption on supported Macs, then the existing four. On unsupported Macs Built-in is shown disabled with the reason.

---

## 4. Model management UX (Settings → Images)

Design rules: one obvious next action; plain words and GB, not paths or flags; every state has a sentence that says what is happening and what to do; follows the app's MUI theme tokens (`var(--oh-*)`) so light and dark both look native; no layout jumps while progress updates. Advanced options (idle time, resolution cap, "Show log", "Remove engine") sit under a quiet **Advanced** disclosure.

### 4.1 Screens
~~~
┌ Image backend   [ Built-in (this Mac)  ▾ ]                          Recommended ┐
│                                                                                  │
│  ● Ready · FLUX.2 Klein 4B                              [ Test ]  [ Make a test image ]
│    Creates and edits images on this Mac. Uses about 7 GB while working.   (est.) │
│                                                                                  │
│  Models                                                      12.4 GB of 410 GB free │
│  ┌────────────────────────────────────────────────────────────────────────────┐ │
│  │ FLUX.2 Klein 4B  ·  Recommended for your Mac (24 GB)                       │ │
│  │ [Create] [Edit]   4.6 GB  ·  needs 16 GB RAM  ·  Apache-2.0      [ Default ✓ ]│
│  ├────────────────────────────────────────────────────────────────────────────┤ │
│  │ Z-Image Turbo     [Create]   5.9 GB · 16 GB RAM · Apache-2.0                 │ │
│  │                   ━━━━━━━━━━━━━━░░░░░░░  3.1 of 5.9 GB · 4 min left  [Pause] │ │
│  ├────────────────────────────────────────────────────────────────────────────┤ │
│  │ FLUX.2 Klein 9B   [Create] [Edit]  9.5 GB · 24 GB RAM · ⚠ Non-commercial    │ │
│  │                                                           [ Download ]       │ │
│  └────────────────────────────────────────────────────────────────────────────┘ │
│  ▸ Advanced                                                                      │
└──────────────────────────────────────────────────────────────────────────────────┘
~~~
First run (nothing installed) collapses to a single card: **"Make images on this Mac. One-time setup downloads about 5 GB (image tools ≈ 1 GB **(est.)**, model 4.6 GB). Nothing leaves your Mac except the downloads."** with a primary **Set up** button that installs the engine *and* downloads the recommended model in one flow, with a single progress bar and the current step as its label.

### 4.2 Curated catalog
Shipped as `src-tauri/imagemodels/catalog.json` (same pattern as `cost/chips.json`). Sizes and licenses below were read from the Hugging Face API on 2026-12-13 (`mflux-community/*` repos, ungated) [[S6]](#sources). **RAM need is an estimate** until replaced by measured peaks from users' own runs.

| Model (repo suffix) | Create | Edit | Download | RAM (est.) | License | Notes |
|---|:-:|:-:|--:|--:|---|---|
| **FLUX.2 Klein 4B** q4 `flux2-klein-4b-mflux-q4` | ✓ | ✓ | 4.6 GB | 16 GB | Apache-2.0 | **Default.** q3 for <16 GB, q6 for ≥24 GB, q8 (8.6 GB) for ≥36 GB. No negative prompt [[S3]](#sources) |
| **Z-Image Turbo** q4 `z-image-turbo-mflux-q4` | ✓ | – | 5.9 GB (q8 11.0) | 16 GB | Apache-2.0 | Strong realism; 9 steps; slower per step on M1 Max than Klein 4B [[S2]](#sources) |
| **FLUX.2 Klein 9B** q4 `flux2-klein-9b-mflux-q4` | ✓ | ✓ | 9.5 GB (q8 17.9) | 24 GB | **FLUX non-commercial** | Better quality; license gate |
| **Qwen-Image-Edit 2511** q4 `qwen-image-edit-2511-mflux-q4` | – | ✓ | 29.0 GB (q8 37.5) | 48 GB+ | Apache-2.0 | Heavy; "Advanced", hidden below 48 GB |
| **FLUX.1 Kontext dev** q4 `flux-1-dev-kontext-mflux-q4` | – | ✓ | 9.6 GB | 24 GB | **FLUX.1-dev non-commercial** | Classic edit model |
| **FLUX.1 schnell** q4 `flux-1-schnell-mflux-q4` | ✓ | – | 9.6 GB | 24 GB | Apache-2.0 | Older, fast |

Not shown in v1 (listed by mflux but excluded to keep the list short): Qwen-Image 2.1 Turbo (license "qwen-research", not Apache), Krea 2, FIBO, Ideogram 4, ERNIE and the rest. Adding one is a catalog entry plus a `family` handler in `server.py`.

**Default by RAM tier** (reusing mflux's own cut-offs [[S2]](#sources)):

| Mac memory | Default | Behavior |
|---|---|---|
| < 16 GB | Klein 4B **q3** | Warn "may be slow or fail"; 768 px cap |
| 16–23 GB | Klein 4B q4 | 1024 px cap |
| 24–35 GB | Klein 4B q6 | 1024 px |
| ≥ 36 GB | Klein 4B q8 | 2048 px cap (existing `MAX_SIDE`); offer 9B |
| ≥ 64 GB | q8 default, bf16 optional | — |

### 4.3 Download behavior (in Rust, `imagemodels.rs`)
- **File list and checksums** come from `GET https://huggingface.co/api/models/<repo>?blobs=true`, which returns each file's size and, for large files, `lfs.sha256` (verified for the Klein 4B q4 repo: 13 files, largest `transformer/0.safetensors` 2.1 GB) [[S6]](#sources). Total bytes for the progress bar are the sum of those sizes.
- **Download** each file from `/resolve/main/<file>` with `reqwest` streaming into `<file>.part`; the endpoint answers `accept-ranges: bytes` [[S6]](#sources), so **resume** is a `Range: bytes=<have>-` request. Verify SHA-256 (`sha2` is already a dependency), then rename. Small files have no checksum; size must match.
- **Progress** over a Tauri `Channel<ModelDownloadEvent>` exactly like `PullEvent` (bytes done/total, current file, bytes/s). UI shows percent, "3.1 of 5.9 GB", time left, **Pause**/**Resume**/**Cancel**. Closing the app mid-download is safe; the next launch offers "Resume".
- **Disk-space check before starting**: free space on the volume (via `/bin/df -k <dir>`, no new crate) must be ≥ remaining bytes × 1.1 + 2 GB headroom. Otherwise the card says "Needs 6.8 GB free; you have 3.2 GB" and the button is disabled.
- **Delete**: confirm sheet "Remove FLUX.2 Klein 4B? Frees 4.6 GB. You can download it again." Refuses while the model is loaded or in use (unloads it first with a prompt). If the deleted model was the default, the UI picks the next installed one or returns to "Set up".
- **Completeness**: a model folder only counts as installed once every file is verified and a `complete` marker is written. Partial folders show "Resume", never "Ready".
- **Licenses**: non-Apache models require ticking "I've read the license" (link to the model card) before download. We display what the Hub says; we don't give legal advice.
- No Hugging Face token needed for the catalog (all repos `gated: false`). A token field is out of scope.

---

## 5. Tool behavior

### 5.1 When the tools are offered
`tool_defs(settings, readiness)` offers:

| Provider state | `image_generate` | `image_edit` |
|---|:-:|:-:|
| Built-in, engine installed, ≥1 model installed | ✓ | only if an **edit-capable** model is installed (PR B) |
| Built-in, not installed or no model | ✗ | ✗ |
| Other providers | unchanged | unchanged |

"Works" means **installed and smoke-tested** (the `ready.json` marker), not "process currently running": the engine starts on demand. `image_note()` (the system-prompt hint) already switches wording by whether `image_generate` is offered; add one line for Built-in telling the model that the first image after idle takes longer. When the tools aren't offered, the existing text tells the model to point the user to Settings → Images and to offer an SVG instead.

### 5.2 Contracts
**`image_generate`** keeps today's schema (`prompt`, `negative_prompt`, `width`, `height`, `seed`, `file`) and adds **`steps`** (integer, 1–50; default from the catalog, e.g. 4 for Klein distilled, 9 for Z-Image Turbo). For Built-in, `negative_prompt` is **omitted from the schema** when the loaded family doesn't support it (FLUX.2 doesn't [[S3]](#sources)), so the model isn't invited to use a dial that does nothing. Sizes are clamped to the RAM-tier cap and rounded to a multiple of 16 (the current code rounds to 8; whether FLUX.2 needs 16 is **to verify** in the spike).

**`image_edit`** (PR B) keeps `prompt`, `path`, `seed`, `file` and gets `steps`. For Built-in Klein edit, **`strength` is not a thing**: Klein edits by in-context reference, and the documented call takes no strength [[S3]](#sources). The schema drops `strength` for that family and keeps it for Draw Things/ComfyUI. With no `path`, it edits the latest image in the chat (existing behavior).

**Result text** (the model's view and the card's):
~~~
Saved images/red-fox-in-snow.png (1024×1024, 812 KB) with the built-in image engine (FLUX.2 Klein 4B, q4) in 31.4 s: seed 42, 4 steps, peak memory 7.1 GB. The user can see it in the chat.
~~~
It still starts with `Saved <path>.png`, so the `ToolCallCard` path regex and inline display keep working; the image is returned in `Outcome.images` exactly as now. The extra facts (model, steps, seed, seconds, load seconds, peak memory) are also stored with the tool step so the learning features can read them.

### 5.3 Errors the model sees
Reuse the existing markers: `[setup]` = user must act, do not retry; `[unreachable]` = not running; `explain()` turns them into instructions.

| Situation | Marker | Text (sketch) |
|---|---|---|
| Engine not installed / no model | `[setup]` | "The built-in image engine isn't set up. Tell the user to open Settings → Images and press Set up. Don't retry." |
| Unsupported Mac | `[setup]` | "Built-in images need an Apple-silicon Mac on macOS 14 or later." |
| Out of memory | `[setup]` | "FLUX.2 Klein 4B ran out of memory at 2048×2048. Try 1024×1024, or choose a smaller model." |
| Helper crashed, restarted once | (retry inside) | silent on success; else "[unreachable] the image engine stopped twice. Ask the user to open Settings → Images → Show log." |
| Edit with a create-only model | `[setup]` | "The selected model can only create images. Install FLUX.2 Klein 4B (it can edit) in Settings → Images." |
| Edit without an image | plain | existing text (no image in chat; attach one or give `path`) |

---

## 6. The learning angle

OpenHarness exists to teach how harnesses and models behave. Image models are a good fit: the same prompt on different models differs visibly and measurably.

**In PR A (free, because the helper already measures them):** every image result records `model, quantize, steps, seed, size, seconds, loadSeconds, peakBytes` in the tool result text and in the run trace as a step like the existing `image_review` step, so Runs and the debugger show "FLUX.2 Klein 4B q4 · 4 steps · 27.1 s · 7.1 GB". The same numbers (measured peak per model) replace the RAM estimates in the catalog UI over time ("Used up to 7.1 GB on this Mac last time").

**PR C (optional follow-up, not part of the requested two PRs):**
1. **Image bake-off** next to Compare: pick 2–4 installed image models, one prompt, one seed and step count (or each model's default), run them **one at a time** (as the existing text bake-off does so memory isn't shared), then show a side-by-side grid with time, peak memory and settings under each image. A "Which is best?" pick records a human preference.
2. **Experiment card**: add `CardKind::Image` (alongside `Probe`, `Bakeoff`, `Lab`) holding the prompt, per-model settings, timings, peak memory, thumbnails and the preference, with a rerun recipe. As with the other cards, results on another machine are "similar", not identical.
3. **Optional automatic judge**: reuse `imagereview.rs` (a vision model answers PASS or REDO against a rubric) to give each image a coarse score. Off by default; the human pick is the primary signal.
4. **Image probe pack** (JSON only, no code, like the built-in pack): two parts. *Chat-model probes* that use the existing `Expect::ToolCall` check: "does this chat model call `image_generate` with a usable prompt when asked for a picture, and refuse to when the tool isn't offered?" And *image-model prompts* for the bake-off with a one-line "what this teaches" each: text rendering, counting, spatial layout, style, and (after PR B) "edit instruction following".

Estimated size of PR C: ~1,500 LOC **(est.)**; it can be planned in detail once A lands.

---

## 7. Delivery: two PRs off `main`

Common rules for every PR: branch off `main`; Michael merges before the next starts. CI must be green **including macOS**: `npm run build`, `npm test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Include **light and dark screenshots** and a **README update** (the Image generation bullet, the "Settings → Images" text and the `imagegen.rs` line in the file map; add the new files).

**macOS/cfg and dead-code watch-list** (CI is one `macos-latest` job, so Linux/Windows-only code would never compile there, and clippy treats unused code as an error):
- No `#[cfg(target_os = …)]` for the platform gate. Use runtime checks (`std::env::consts::ARCH`, `sw_vers`) so the code is compiled and linted everywhere and tests can fake the answers.
- Anything used only by tests lives inside `#[cfg(test)] mod tests` (like the existing `png()` helper). A non-test helper called only from tests fails `-D warnings` as dead code.
- Tests never need MLX, Python packages or the network. Process-lifecycle tests use a stub child (`/bin/sh`, or `python3` standard library; the suite already requires `python3`) and a loopback fake HTTP server (the `fake_server` pattern in `imagegen.rs` tests). Real mflux runs only in a manual checklist and an `#[ignore]`d test.
- `include_str!` for `server.py` and the catalog: paths are relative to the source file; a missing file is a compile error, caught immediately in CI.
- New `Channel<T>` events: derive `Serialize` with `rename_all = "camelCase"` like `PullEvent`; mirror the types in `src/api.ts`.
- `cargo fmt`: long `json!` blocks and `format!` strings are reflowed by rustfmt; run it before pushing.
- Frontend: `npm run build` includes the TypeScript check; keep `ImageGenSettings` in `api.ts` and the Rust struct in lockstep (camelCase).

### PR A: engine, models, Built-in provider (generation)

**Scope**
- Engine installer, supervisor, `server.py` (`/health`, `/load`, `/generate`, `/unload`, `/shutdown`, `/cancel`), exit hook, orphan guard.
- Model catalog, downloader (resume, checksum, disk check, delete), progress channel.
- Provider `builtin` in `imagegen.rs`: settings, `label`, `can_generate`, `save`, `run`, `check` (reports installed / loaded / last smoke test; maps the existing **Check** button), readiness-gated `tool_defs`, `steps`, richer result text, error table of §5.3.
- Settings UI (§4): provider entry, setup card, model cards, progress, advanced section, "Make a test image".
- Metrics recorded in tool results and trace (§6).
- Existing "Ollama removed image generation" error and Check button: **keep as is**; only add tests that the Built-in path doesn't regress them.

**Files to touch**
| New | Modified |
|---|---|
| `src-tauri/src/imageengine.rs` (install, supervise, HTTP client) | `src-tauri/src/imagegen.rs` (provider, gating, run, check, tests) |
| `src-tauri/src/imagemodels.rs` (catalog, downloader, disk space) | `src-tauri/src/lib.rs` (mods, `AppState` field, ~6 commands, exit hook, `invoke_handler`) |
| `src-tauri/engine/server.py`, `requirements.txt` | `src-tauri/src/agent.rs` (`Env` construction ~L2194, tool defs ~L528, `image_note` wording) |
| `src-tauri/imagemodels/catalog.json` | `src/api.ts` (types, commands, events) |
| `src-tauri/fixtures/hf_image_model.json` (Hub API sample) | `src/components/ImageGenSection.tsx` (picker, remove duplicate `offeredTools`) |
| `src/components/ImageEngineSection.tsx`, `ImageModelCard.tsx` and tests | `src/components/ToolCallCard.tsx` ("Loading model…" state, metrics line) |
| | `src/preview.tsx` (preview fixtures for screenshots), `README.md` |

No `Cargo.toml` change expected. No `tauri.conf.json` or capability change (all work is Rust-side commands).

**Tests**
- *Rust*: settings validation (`builtin` needs no URL; unknown provider still rejected; old settings JSON still loads); `tool_defs` gating matrix; catalog invariants (unique ids, sizes > 0, license present, RAM tiers monotone); downloader against a fake Hub (file list, full download, **resume from a partial file via Range**, checksum mismatch deletes the file and errors, disk-space refusal with an injected free-space function, cancel); supervisor with a stub child (listening handshake, health timeout, crash → one restart → second crash stops, idle shutdown with a short injected timeout, parent-death exit); `run()` against a fake engine (NDJSON steps → outcome text includes model/seed/steps/peak; OOM → `[setup]` text; busy → queue); provider regression tests for `openai`/`drawthings`/`comfyui` and the Ollama note.
- *Python*: `server.py --fake` serves a 1×1 PNG without mflux; exercised from `cargo test` (`python3`, stdlib only).
- *Frontend (vitest)*: `ImageEngineSection` states (unsupported Mac, not installed, installing, downloading, paused, ready, error), RAM-tier default pick, delete confirm, non-commercial license checkbox, disabled button when disk space is short; `ImageGenSection` provider list; offered-tools line matches backend.
- *Manual checklist on a real Apple-silicon Mac* (recorded in the PR): fresh install end to end, generate at 512/1024, kill the helper mid-image, quit the app and confirm no `python` left behind, idle unload frees memory (Activity Monitor), disk-full refusal, offline behavior after install.

**Size** **(est.)**: Rust ≈ 1,500 LOC (engine 600, models 400, imagegen changes 250, lib/agent 150, plus ≈ 700 LOC of Rust tests), Python ≈ 250, TS/TSX ≈ 700 plus ≈ 400 of tests, JSON ≈ 150. **Large (~3,500 LOC including tests).** If review load is a concern, the natural split is "A1 engine + provider with a single hard-coded default model" and "A2 model manager UI"; I'd keep it one PR per your two-PR preference unless it passes ~4,000 LOC.

**Acceptance criteria**
1. On a clean Apple-silicon Mac (macOS 14+), Settings → Images → Built-in → **Set up** installs the engine and the recommended model with visible progress, then a test image appears. No terminal, no other app.
2. In a chat, "draw a red fox in snow" calls `image_generate` and the image shows inline and is saved under `images/`; the card shows model, seconds, peak memory.
3. Closing the app leaves no helper process; killing the helper mid-image gives a clean error and the next call recovers.
4. With the engine idle past the timeout, helper memory is released.
5. With Built-in unset or not ready, no image tools are offered and the model is told how to fix it; the other three providers behave exactly as before (existing tests pass unchanged).
6. Interrupting a download and relaunching resumes (no re-download of finished files); a corrupted file is detected.
7. Intel or macOS 13: Built-in is disabled with a clear reason; nothing crashes.
8. All five CI commands green on macOS; light and dark screenshots and README update included.

### PR B: editing

**Scope**
- **Built-in edit**: `POST /edit` in `server.py` using the family's edit class (Klein: `Flux2KleinEdit`); stage the source image (workspace file or chat's latest image via the existing `source_image()`) to `engine/out/`; `image_edit` offered only when an edit-capable model is installed; dropped `strength`/`negative_prompt` for Klein; clear error when the default model is create-only.
- **OpenAI-compatible edits**: `openai()` stops refusing edits when an **Edit model** is set; it sends **multipart** `POST {base}/v1/images/edits` (`reqwest` multipart feature is already on) with `image`, `prompt`, `model`, `size`, `n=1`, `response_format=b64_json` and reads `data[0].b64_json` [[S13]](#sources). Exact accepted fields on `mlx-openai-server` are **to verify** against its source (its README lists the route but not the fields) [[S5]](#sources). `can_edit()` becomes true for `openai` when an edit model is configured; add the field and a "Test" that lists `/v1/models`.
- Catalog: edit-capable flags light up (Klein 4B/9B, Qwen-Image-Edit, Kontext); the card's **Edit** chip is real.
- Result text and metrics for edits ("edited from images/fox.png").
- Update the Draw Things/ComfyUI help text only if wording changes; no behavior change.

**Files to touch**: `imagegen.rs` (`openai()` multipart branch, `can_edit`, `tool_defs` variants, errors), `imageengine.rs` (+`/edit`), `engine/server.py`, `catalog.json`, `ImageGenSection.tsx` (Edit model field), `ImageEngineSection`/`ImageModelCard` (edit chips), `api.ts`, `agent.rs` (the existing `image_edit` tests at ~L5400–5500 stay green), `README.md`.

**Tests**: fake-server test that asserts the multipart request (boundary, `image` part with filename and content type, `prompt`, `model`, `size`), response parsing, HTTP 404/400 handling; Built-in edit against the fake engine (staged file path, metrics text, "edited from the latest image in the chat"); gating matrix (create-only model installed → no `image_edit`); schema variants per family; update the existing assertion that the OpenAI-compatible provider can't edit; frontend states for the Edit-model field and chips.

**Size** **(est.)**: Rust ≈ 500 LOC + 350 tests, Python ≈ 80, TSX ≈ 200 + 120 tests. **Medium (~1,300 LOC).**

**Acceptance criteria**
1. With Klein 4B installed, "make the fox blue" on the last image creates a *new* file next to the original (source never overwritten) and shows it inline.
2. `image_edit` is absent when only a create-only model is installed, and the model is told why.
3. Pointing the OpenAI-compatible provider at a server with `/v1/images/edits` and setting an Edit model enables `image_edit` there; the multipart request matches the test.
4. `strength` appears only for providers that honor it.
5. Draw Things, ComfyUI and generation paths unchanged; CI green on macOS; screenshots and README included.

### PR C (optional): learning features. See §6. Plan in detail after A.

---

## 8. Risks and open questions

| Risk | Detail | Mitigation |
|---|---|---|
| **Hidden Python dependency** | mflux pulls `torch ≥ 2.13`, `transformers`, `opencv-python` and more [[S1]](#sources); install size and first-run time are **(est.)** 0.5–1.5 GB and several minutes. mflux's project moved orgs in Aug 2026 and ships often (v0.24.0) | Exact version pins; own protocol layer so swapping engines is local; spike measures real size/time before PR A is finalized; "Remove engine" deletes one folder |
| **Wrong-platform users** | MLX needs Apple silicon and **macOS ≥ 14** [[S8]](#sources); OpenHarness supports 13+ and the release workflow builds Intel | Runtime gate, clear message, other providers unchanged. Open question: raise the app's floor? (not needed for this) |
| **Model licenses** | FLUX.2 Klein 9B, FLUX.1 dev and Kontext carry FLUX non-commercial licenses; Qwen-Image 2.1 Turbo is "qwen-research" [[S6]](#sources). Klein 4B, Z-Image and Qwen-Image(-Edit) 2511/2512 are Apache-2.0 | Default is Apache-2.0; license chip and acknowledgement for the rest; don't bundle weights |
| **Disk usage** | 4.6–38 GB per model; engine ≈ 1 GB **(est.)** | Sizes and free space shown before download; delete UI; everything in one folder; open question: let users move `engine/models` to an external drive (mflux supports other cache locations via env vars [[S2]](#sources)) |
| **First-run time** | Engine install plus ~5 GB download | One guided flow, resumable steps, background-friendly; chat still works meanwhile |
| **Memory pressure** | A 16 GB Mac running a chat model *and* an image model can swap | RAM-tier defaults, resolution caps, idle unload, a clear OOM message; the text model and image engine are not run at once by design unless RAM allows (open question: unload the Ollama model first?) |
| **Notarization, hardened runtime, sandbox** | Today the app ships **ad-hoc signed** unless Apple secrets are set (release workflow) and already runs `sandbox-exec` for tools; the config shows no App Sandbox. A notarized build spawning a downloaded `uv`/Python/`.so` files as a *child process* should be allowed, but that is **to verify** on a clean user account with a signed build. Quarantine flags on downloaded binaries also **to verify** | Spike on a signed test build before merging PR A; fall back to verifying hashes and documenting the "Open Anyway" path |
| **Network surprises** | Three hosts: GitHub (uv), PyPI, Hugging Face | Listed on the setup screen; helper runs with `HF_HUB_OFFLINE=1`; no telemetry |
| **Upstream churn** | mflux APIs/model names change quickly (a dozen new models in 2026 per its table) | Pin; protocol version; catalog is data; weekly-ish bump PRs are one line |
| **Cancel semantics** | In-process stop at a step boundary is documented for the CLIs, not confirmed for the Python API [[S2]](#sources) | Spike; worst case kill-and-restart (costs a model reload) |
| **Output size/dimensions** | FLUX.2 size multiple (8 vs 16) unverified | Test in the spike; clamp conservatively |

**Questions for Michael**
1. Is a ~1 GB hidden Python environment acceptable, given the alternative is no built-in images (or a much larger candle project)?
2. Default to Apache-2.0 models only (my recommendation), with non-commercial models as opt-in?
3. Should Built-in make editing wait for PR B, or must PR A ship with edit stubbed in the UI as "coming next"? (Plan assumes the Edit chip is hidden until B.)
4. Keep Draw Things and ComfyUI in the picker, as planned, or demote them under "Other backends"?
5. Idle unload default 10 min: fine, or should it be "until the chat ends"?
6. Want PR C (bake-off, card, probe pack) queued right after B?

**Pre-implementation spike (half a day, before coding PR A)**: on Apple silicon, build the venv by hand, measure env size and install time, time Klein 4B q4 create and edit at 512/768/1024, record `get_peak_memory`, confirm weights are shared between `Flux2Klein` and `Flux2KleinEdit`, test cancel, confirm size multiple, and try the signed-build question above. Results replace the **(est.)** and **(to verify)** marks.

---

## Sources
Checked 2026-12-13 unless noted.

- **S1** mflux on PyPI (v0.24.0, MIT, deps, model table): https://pypi.org/project/mflux/ — repo: https://github.com/mflux-community/mflux
- **S2** mflux common docs (quantization, local model paths, memory/low-RAM/SSD stream, SIGTERM, M1 Max timings): https://github.com/mflux-community/mflux/blob/main/src/mflux/models/common/README.md
- **S3** mflux FLUX.2 docs (Klein 4B/9B, `Flux2Klein`, `Flux2KleinEdit`, no negative prompt): https://github.com/mflux-community/mflux/blob/main/src/mflux/models/flux2/README.md
- **S4** mflux Z-Image docs: https://github.com/mflux-community/mflux/blob/main/src/mflux/models/z_image/README.md
- **S5** mlx-openai-server (v1.8.1, endpoints, config names, pins): https://pypi.org/project/mlx-openai-server/ — repo: https://github.com/cubist38/mlx-openai-server
- **S6** Hugging Face model pages/API for sizes, licenses, ranges, checksums: https://huggingface.co/mflux-community/flux2-klein-4b-mflux-q4 · https://huggingface.co/mflux-community/z-image-turbo-mflux-q4 · https://huggingface.co/mflux-community/flux2-klein-9b-mflux-q4 · https://huggingface.co/mflux-community/qwen-image-edit-2511-mflux-q4 · https://huggingface.co/mflux-community/flux-1-dev-kontext-mflux-q4 · https://huggingface.co/mflux-community/flux-1-schnell-mflux-q4 · https://huggingface.co/mflux-community/qwen-image-2-1-turbo-mflux-q4 · API example: https://huggingface.co/api/models/mflux-community/flux2-klein-4b-mflux-q4?blobs=true
- **S7** Ollama v0.32.6 release notes ("Experimental image generation has been temporarily removed"): https://github.com/ollama/ollama/releases/tag/v0.32.6
- **S8** MLX install requirements (Apple silicon, macOS ≥ 14): https://ml-explore.github.io/mlx/build/html/install.html · peak memory API: https://ml-explore.github.io/mlx/build/html/python/_autosummary/mlx.core.get_peak_memory.html
- **S9** uv: managed Python https://docs.astral.sh/uv/concepts/python-versions/ · env vars https://docs.astral.sh/uv/reference/environment/ · release 0.13.15 (aarch64 macOS tarball 14.3 MB + .sha256) https://github.com/astral-sh/uv/releases/tag/0.13.15
- **S10** candle: https://github.com/huggingface/candle · Stable Diffusion example https://github.com/huggingface/candle/tree/main/candle-examples/examples/stable-diffusion · FLUX-on-Metal issue https://github.com/huggingface/candle/issues/2406
- **S11** Apple Core ML Stable Diffusion: https://github.com/apple/ml-stable-diffusion
- **S12** Tauri sidecar (`externalBin`, per-target-triple binaries): https://v2.tauri.app/develop/sidecar/
- **S13** OpenAI "Create image edit": https://platform.openai.com/docs/api-reference/images/createEdit
- **Repo** (`mrlynn/openharness`, `main`): `src-tauri/src/imagegen.rs`, `agent.rs`, `lib.rs`, `src/components/ImageGenSection.tsx`, `ToolCallCard.tsx`, `.github/workflows/ci.yml`, `release.yml`, `src-tauri/Cargo.toml`, `tauri.conf.json`; latest image change https://github.com/mrlynn/openharness/commit/7fddeba8f7dc913746fecf02b6c3710e8ab452cf
