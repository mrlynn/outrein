# First run

What a person sees the first time Outrein opens, in `src/firstrun/`. Two screens, then a chat. Show Welcome… in ⌘K, or **Show first run** in Settings › General, opens it again.

| Screen | On screen | Behind it |
| --- | --- | --- |
| Welcome | This Mac's chip, memory and free disk; one recommended model and why; Choose another; or Use what you already have | `first_run_plan` in Rust, a scan of models already here, and a probe of Ollama, LM Studio, MLX, OMLX and other OpenAI-compatible servers |
| Ready | Download progress with size, speed and time left; Pause; Keep exploring | The built-in engine download (`engine_download`), which resumes from the bytes already here |

On a Mac with no model, the recommended one starts downloading by itself while the person reads the first screen. They can pause it or choose another. It waits for a click when a model or a server with models is already here, the disk is short, an earlier download was left unfinished, or the first run was opened again from the app.

Every model offered has passed the starter gate on the built-in engine; see [starter-models.md](starter-models.md). Which one a Mac gets is guidance from model size against its memory, not a measured speed. Every Mac is offered Qwen3.5 4B first, with a sentence such as "Your Mac has 16 GB of unified memory, so this model runs well and leaves room for your other apps." It is the smallest download and the quickest to answer. **Choose another** adds Qwen3.5 9B from 16 GB of memory, and Gemma 4 12B, which can look at pictures, from 24 GB. A Mac with 8 GB has no second choice, so the button isn't there.

If a download fails, the screen names the problem in plain words and one fix: no network, not enough disk, download interrupted, or the engine didn't start.

Both screens ask **Shall I sit in on your meetings?** A yes downloads the two models for it, one for the words and one that tells speakers apart, beside the chat model. Neither blocks the first chat, and the foot of the sidebar shows how far they are. The question isn't there before macOS 14.4 or when the models are already here. After **Not now** it waits on Home with the rest.

Optional extras — meetings, the command line tool, dreaming, and importing chats from ChatGPT or Claude — wait on Home as a **Set up later** checklist. They are not steps in the first run.

The first chat shows four starters: write with me, a simple recipe, Listen, and private by default. A tiny warm-up call runs once the model is ready, so the first real reply can stream sooner.

## Models already on this Mac

`src-tauri/src/localmodels.rs` looks in the engine folder, Ollama, LM Studio, oMLX, Hugging Face, llama.cpp, Jan, GPT4All, and folders the person adds. It never looks in Desktop, Documents or Downloads by itself.

## Looking at it

`npx vite --port 5199`, then:

| Hash | Screen |
| --- | --- |
| `/?preview=1#welcome-empty` | A new Mac, one recommended model |
| `/?preview=1#welcome-auto` | A new Mac, its download already started |
| `/?preview=1#welcome` | A Mac that already has Ollama models |
| `/?preview=1#welcome-choose` | Choose another |
| `/?preview=1#welcome-download` | Download in progress |
| `/?preview=1#welcome-fail-network` | No network |
| `/?preview=1#welcome-fail-disk` | Not enough disk |
| `/?preview=1#welcome-fail-interrupted` | Download interrupted |
| `/?preview=1#welcome-fail-engine` | Engine didn't start |
| `/?preview=1#welcome-chat` | First chat starters |
| `/?preview=1#welcome-setup` | Set up later on Home |

Add `&scheme=dark` for the dark look.

## After leaving with a download under way

The engine's download belongs to the app, not to the first run (`src/ui/engineDownload.ts`). The sidebar card stays until the person deals with it. Pause keeps the files, so Resume picks up where it left off.

![The download at the foot of the sidebar](first-run/download-in-sidebar.png)
