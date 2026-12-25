# Making an assistant by asking for one

"Please create me an assistant that plans our dinners" makes one. It works on Home and in every chat, in a project's chat, and in the ⌥Space panel, with any model, and with tools off.

![Olive, made from a sentence](assistant-by-asking/made-light.webp)

## What happens

1. **The words are noticed** (`asks` in `src-tauri/src/maker.rs`). A sentence has to ask for a new assistant: "make me an assistant that…", "I need a patient maths assistant for…". "How do I create an assistant?", "make my assistant shorter" and "build an assistant app" are answered as usual.
2. **The model in use drafts it**, in one structured reply: whether the person really wants an assistant, what it could and couldn't do here, and its name, job, voice, greeting and permissions. It is told what is set up on this Mac today: web search, connected apps, and whether it can see pictures. The last few messages come along, so "an assistant that does this" works.
3. **The draft is checked.** Unknown permissions, voices and apps are dropped, a name in use is replaced, and for a job at set times the answer points to the [Schedule tab](assistant-schedules.md). Each thing it says it can't do has to quote the request, because small models like to list limits nobody asked about.
4. **It is saved, and the answer says what it can and can't do**, with **Talk to** and **Edit** under it. If nothing useful is possible, nothing is made and the answer says why.

If the message turns out to be about something else, it is answered as usual.

## What a new assistant may do

It may read files, like a blank one in the sheet. Changing files, going online, running commands and using an app are switched on only when the draft says the job needs them, or, for files, when the request asks for one to be written. Edits are shown first, and tools that ask before they run still ask. It uses whichever model you are using.

An app that isn't connected yet can still be part of the job. The answer says to connect it.

## Choices

- **No tool.** A tool for this would sit in every request for a small model to read past, would need tools on, and would change the prompt the starter models were checked with. Noticing the words costs nothing on other messages.
- **No question first.** The person asked for it, and an assistant is easy to change or delete.
- **Not in recipes, threads, goals or the terminal.** Recipes keep to their own steps, and in the others nobody is there to ask for one.

## Limits

- Requests are noticed in English only.
- Changing an existing assistant by asking isn't built. **Edit** opens it.

## Trying it with a real model

```sh
cd src-tauri
OUTREIN_MAKER_URL=http://127.0.0.1:8080/v1 cargo test maker::tests::real -- --ignored --nocapture
```

`OUTREIN_MAKER_ASK` tries one request of your own.
