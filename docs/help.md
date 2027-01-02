# Asking Outrein about itself

Outrein can answer questions about its own features, such as "Can you read my calendar?", "How do I change the voice?" or "Can you run code?". The answers come from a short note in the prompt and a user guide that ships with this version of the app.

## What the model sees

Every chat gets a short **About Outrein** note. It stays the same from turn to turn, so the prompt cache can keep it. The note tells the model to look details up with `outrein_help` rather than invent them.

When tools are on, the model also gets **`outrein_help`**. That tool searches the bundled guide and returns the best two or three sections, with their titles. It is read-only and starts at Allow.

The model also gets **`outrein_status`**. That tool answers what model the chat is on, whether memory is on, what is connected, and which Talk model is in use. It reads the current settings and reports names, on or off, and counts. It is read-only and starts at Allow.

If the guide does not cover the question, the model is told to say it does not know, or that the feature is not supported.

## The guide

The guide is written for people using Outrein, not for people building it. It covers chat, models, tools, Calendar and the other Connect apps, memory, Talk and Pip's voice, Settings, shortcuts, and a list of things this version does not do.

Facts that change with the code are filled in from the app itself: tools, Settings tabs, keyboard shortcuts, model servers and connectors. A check fails if a user-visible tool or setting has no guide entry.

The internal `docs/` plans and evidence files are not given to the model.

## Live state

The guide describes what Outrein can do. `outrein_status` reports what is on right now: the chat model, memory, connections, model servers, web search, and the Talk model. It never includes keys, tokens, addresses, file contents, memory text, or personal notes. The read-aloud voice is chosen in Settings and is not stored with the chat, so the tool does not name that voice.

## Prove

```sh
outrein prove --suite help --out ~/outrein-prove-help
```

This scores whether `outrein_help` returns the right sections for about 30 questions, including a few about features that do not exist and a few that ask for live state. Those live-state questions should land on the status section, which tells the model to call `outrein_status`. Pass `--models` when a local model is available, to also score the model's answers.

## Privacy

The guide, the help search and the status report stay on this Mac. They do not read your chats or files. The status report does not include secrets or personal notes.
