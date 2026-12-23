# First run

What a person sees the first time Outrein opens, in `src/firstrun/`. It covers
the window until it's finished or skipped (`outrein.onboarded` in
localStorage), and Show Welcome… in ⌘K opens it again.

| Step | On screen | Behind it |
| --- | --- | --- |
| Hello | Pip asks for a name | Engine status, this Mac's chip, memory and disk, model servers, and the scan all start at once |
| You | What for, how much experience, anything else | Orders the models and starters, and sets how much is explained |
| Model | Models already here, then downloads that fit | Links or downloads the pick in the background |
| Style | Answer length, light or dark, Pip's look | Applies at once |
| Ready | The model's own hello, with its speed | A Quick Ask call: no tools, no chat saved |

The name, answers and style are saved with the memory settings (Settings ›
Memory). Text already there is kept, and running it twice adds nothing twice.

## Models already on this Mac

`src-tauri/src/localmodels.rs` looks in:

- the built-in engine's own folder
- Ollama: `~/.ollama/models`, or `OLLAMA_MODELS` (both manifest layouts)
- LM Studio: the home in `~/.lmstudio-home-pointer`, and `downloadsFolder` in its settings
- oMLX: `~/.omlx/models`
- Hugging Face: `~/.cache/huggingface/hub`, or `HF_HUB_CACHE` / `HF_HOME`
- llama.cpp: `~/Library/Caches/llama.cpp`, or `LLAMA_CACHE`
- Jan and GPT4All, under `~/Library/Application Support`
- folders the person adds

It never looks in Desktop, Documents or Downloads by itself, because macOS would
ask for permission. The scan reads file listings, Ollama's manifests and GGUF
headers (`gguf.rs`), not weights.

`adopt_local_model` puts a model in the engine by linking it: a hard link on the
same disk, so it stays if the other app deletes its copy, or a symlink from
another disk. Nothing is copied.

Some models can't run in the engine, and `problem` says why. The surprising case
is Ollama: it published some models (gpt-oss, Gemma 3 and vision models among
them) as GGUF files in its own layout and rewrites them as it loads. Upstream
llama.cpp can't read those, so the scan checks for the same marks as Ollama's
compatibility layer. They are still offered when Ollama is running.

## Looking at it

`npx vite`, then `/?preview=1#welcome` (a Mac with models) or
`/?preview=1#welcome-empty` (a new Mac). `&step=2` before the `#` opens on a step.

## After leaving with a download under way

The engine's download belongs to the app, not to the first run (`src/ui/engineDownload.ts`).
`DownloadCard` shows it at the foot of the sidebar on every screen, and
`DownloadBadge` shows a ring beside the sidebar button while the sidebar is hidden.

The card stays until the person deals with it. A finished model offers a chat. A
stopped or failed one says why and offers to carry on. The unfinished request is
kept in local storage, so the card is still there after a restart. It waits for a
click rather than starting several gigabytes unasked. Dismissing it leaves the
files, so downloading the same model later still resumes.

![The download at the foot of the sidebar](first-run/download-in-sidebar.png)
