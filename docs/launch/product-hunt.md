# Product Hunt (draft)

Do not post this until you mean to.

## Tagline

```
Private local AI on your Mac. Free, open source, no account.
```

## Description

```
Outrein is a native Mac app for open-weight models. Chat, run an agent, and see how the model and the harness behave on this machine.

It can use a built-in llama.cpp engine, or Ollama, LM Studio, MLX, and other local servers. Import chats from ChatGPT or Claude. Keep recipes, memory, and backups on the Mac.

Local models are useful for private work. They still fall short of the strongest cloud models on some hard tasks. Outrein is for people who want the work to stay here.
```

## First comment

```
Maker here. Outrein started as a way to learn how an agent harness and a local model behave together. It is now a daily Mac app: first run offers a model that fits, Auto can pick among the models you have, and Activity holds long work while you do something else.

I am not posting benchmark numbers in this launch. If you want a measurement on your own Mac: `outrein prove --suite quick`.

TODO: after that command, add the report's plain verdict and the machine you ran it on.

Feedback I want: first-run friction, models that fail to call tools, and recipes worth adding to the gallery.
```

## Gallery shot list

Use real app screenshots, light and dark where the site already has pairs. Do not mock results.

1. First run: a model that fits this Mac (`docs/screenshots/first-run/`)
2. Home, light and dark (`docs/screenshots/design/home-light.png` and the matching dark shot if present)
3. Auto / model picker, if a current shot exists; otherwise capture one from a development build
4. Context chip and “What the model saw” (`docs/screenshots/context-chip-*.png`, `context-inspector-*.png`)
5. Memory (`docs/screenshots/memory-view-*.png`)
6. Activity (`docs/screenshots/activity/activity-*.png`)
7. Recipes gallery and Shared (`docs/screenshots/recipes/gallery-*.png`, `shared-*.png`)
8. Import preview (`docs/screenshots/import/import-preview-*.png`)
9. Before and after setup (`docs/screenshots/prove/`) — label sample previews as samples, as the prove docs already do
10. Runs inspector (`docs/screenshots/runs/`)
