# r/LocalLLaMA (draft)

Do not post this until you mean to.

## Title

```
Outrein: a free Mac app for local models, with Auto, recipes, and a visible harness
```

## Body

```
I have been building Outrein, a native Mac app for open-weight models. MIT licensed, no account.

It runs GGUF models with a bundled llama.cpp engine, and it also talks to Ollama, LM Studio, MLX, oMLX, and other OpenAI-compatible servers.

Things that may matter in this sub:
- Auto picks a model that fits this Mac and says why. Remote servers stay out unless you allow them. Ollama cloud models are never picked.
- The model hub sizes GGUF files against the memory this Mac has.
- Agent tools stay behind Allow / Ask / Deny. Shell can run in Seatbelt on macOS.
- Recipes are JSON and Markdown, never code. A small gallery lives in the GitHub repo.
- Each answer can show how full the window was, and what the model saw.
- You can import a ChatGPT or Claude export, and back up to one file.
- `outrein prove --suite quick` compares the adaptive harness off and on, on your machine.

Local models are a good fit when the work should stay on the Mac. They are not a drop-in replacement for the strongest cloud models on every task. Smaller weights miss tools, lose the plot in a long window, and need a machine that can hold them.

TODO: after `outrein prove --suite quick --repeats 3`, paste the report's plain sentence for each model you actually ran. Name the Mac, the macOS version, and the server. Do not invent numbers.

Download: https://github.com/mrlynn/outrein/releases/latest
Site: https://outrein.com
Source: https://github.com/mrlynn/outrein

The first open is unsigned for now (Open Anyway in Privacy & Security). I would like reports of models that work well, and models that do not, on real hardware.
```
