# Asking Outrein about itself

Outrein can answer questions about its own features, such as "Can you read my calendar?", "How do I change the voice?" or "Can you run code?". The answers come from a short note in the prompt and a user guide that ships with this version of the app.

## What the model sees

Every chat gets a short **About Outrein** note. It stays the same from turn to turn, so the prompt cache can keep it. The note tells the model the main areas of the app, and to look details up rather than invent them.

When tools are on, the model also gets **`outrein_help`**. That tool searches the bundled guide and returns the best two or three sections, with their titles. It is read-only and starts at Allow.

If the guide does not cover the question, the model is told to say it does not know, or that the feature is not supported.

## The guide

The guide is written for people using Outrein, not for people building it. It covers chat, models, tools, Calendar and the other Connect apps, memory, Talk and Pip's voice, Settings, shortcuts, and a list of things this version does not do.

Facts that change with the code are filled in from the app itself: tools, Settings tabs, keyboard shortcuts, model servers and connectors. A check fails if a user-visible tool or setting has no guide entry.

The internal `docs/` plans and evidence files are not given to the model.

## Live state

This version's guide describes what Outrein can do. It does not report the model, voice or connections in use right now. Those answers belong to a later live-state tool.

## Prove

```sh
outrein prove --suite help --out ~/outrein-prove-help
```

This scores whether `outrein_help` returns the right sections for about 30 questions, including a few about features that do not exist. Pass `--models` when a local model is available, to also score the model's answers.

## Privacy

The guide and the help search stay on this Mac. The tool does not read your chats or files.
