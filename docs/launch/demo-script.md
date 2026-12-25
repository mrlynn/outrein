# Five-minute conference demo (draft)

A live walkthrough of features that ship today. Use a Mac that already has Outrein and at least two local chat models. Do not invent scores. If you show proof, run it beforehand or say the numbers are from that machine only.

Have ready:

- Outrein installed
- Two local models that fit
- A ChatGPT or Claude export zip with nothing personal, or skip import and say so
- A backup file made from a spare profile, or skip restore
- Optional: `outrein prove --suite quick` already run, with `report.md` open

## 0:00–0:30  What this is

“Outrein is a free Mac app for local models. The model runs here. There is no account. Cloud assistants are stronger on some hard tasks. This demo is about private work, and about seeing the harness.”

Show Home.

## 0:30–1:10  Auto

Start a new chat. If two or more models are available, the picker should be on **Auto**. Send a short question. Open **Why this one?** and read the reason. Switch to a model you pick, then back to Auto.

Say: Auto stays on this Mac. It does not pick Ollama cloud models.

## 1:10–1:50  Memory and context

Send a message that uses a saved memory, or add a memory first. Click the context chip (`6.2k of 8k` or whatever this turn shows). Open **What the model saw**. Point at system text, memories, and anything left out.

Open **Library**, then **Memory**. Search, pin, or scope one fact. Do not show personal memories.

## 1:50–2:30  Recipes and the gallery

Open **Library**, then **Recipes**. Open a built-in starter, or **Shared**. Say the gallery is fetched from GitHub only when that tab is open. Show that a recipe is JSON and Markdown, not code.

## 2:30–3:10  Activity

Start a longer job: a recipe, a download, or a probe if the Lab is visible. Switch to another chat. Open **Library**, then **Activity**. Show Running, and Done if something finished. Mention that Lab, bake-off, and Ollama downloads cannot be stopped from the list yet, if that is still true.

## 3:10–3:50  Import and backup

**File › Import from ChatGPT or Claude…**. Drop the zip, show the preview, do not import a personal archive on stage.

Open **Settings › General › Your data**. Show backup. Say models and saved keys stay out, and the file is not encrypted.

## 3:50–4:30  Prove

Open **Test › Lab › Before and after**, or show a terminal:

```sh
outrein prove --suite quick --repeats 3 --out ~/outrein-prove-quick
```

TODO: if you have a real `report.md` from this Mac, read the plain sentence. If you do not, say the command is how you measure it, and do not quote a number.

## 4:30–5:00  Close

“It is free and MIT licensed. Local models do well when the work should stay here. They still fall short of the strongest cloud models on some jobs. The source is on GitHub.”

Show https://outrein.com and the repo.
