# Show HN (draft)

Do not post this until you mean to.

## Title

```
Show HN: Outrein – a free Mac app for local models, with the harness in view
```

## First comment

```
Hi HN. I built Outrein because I wanted a private place to use open-weight models on a Mac, and I wanted to see what the harness was doing, not only the reply.

It is a native app (Tauri, React, Rust, SQLite). It can run GGUF models with a bundled llama.cpp engine, or talk to Ollama, LM Studio, MLX, oMLX, or another OpenAI-compatible server. There is no account.

What it is for:
- Chat and agent runs with approvals, on this machine
- Auto, which picks a local model and says why
- Recipes, including a small shared gallery on GitHub
- A chip for how full the context window was, and an inspector for what the model saw
- Activity, for long work you walk away from
- Import from a ChatGPT or Claude export
- Backup to one file
- `outrein prove --suite quick`, which runs the same tasks with the adaptive harness off and on

What local models do well here: private drafts, notes, many everyday coding tasks, and work you do not want to send to a cloud API.

Where they fall short: the strongest cloud models are still ahead on some hard reasoning, long messy jobs, and tool use with smaller weights. Speed and quality depend on the Mac and the model. I am not quoting a score in this post.

TODO: run `outrein prove --suite quick --repeats 3 --out ~/outrein-prove-quick` on a named Mac and model, then paste the plain-language verdict from report.md. Do not invent numbers.

Site: https://outrein.com
Source: https://github.com/mrlynn/outrein
Install: brew install --cask mrlynn/outrein/outrein

Builds are not yet signed with an Apple Developer ID, so the first open needs System Settings › Privacy & Security › Open Anyway.

Happy to answer questions about the harness, the local-only default, or how Auto chooses.
```
