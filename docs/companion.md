# Companion connection

`outrein companion` lets another app on the same Mac ask a local model questions, get the answer back as it is written, and have it said with Pip's natural voice. It is made for small helpers, such as one that floats over your other windows and talks with you.

The other app starts the command and keeps it open. They talk through the command's input and output, one JSON message per line. There is no port to open and no key to share. When the other app quits or crashes, its end of the input closes and the command stops, along with any model engine it started on its own (see "Its own engine, when it must" below).

```sh
(echo '{"id":1,"type":"hello","version":1}'; echo '{"id":2,"type":"list"}'; sleep 5) | outrein companion
```

The `sleep` keeps the input open until the list has arrived.

## What it can't do

- **No cloud.** Only a model on this Mac answers. If an assistant is set to a model somewhere else, a model on this Mac answers in its place.
- **No tools.** Apart from "What needs me?", which Outrein answers itself, a question goes to the model with no tools, files, hooks, skills, web or connected apps, and without your memories. A tool call the model makes anyway is ignored. There is nothing to approve.
- **No microphone and no speaker.** The other app turns speech into words and sends the words. It gets sound back and plays it, so it decides when to be quiet.

## Messages

Each message to Outrein has an `id`, a number the other app picks, and a `type`. Every answer carries the same `id`. A request ends with exactly one `hello`, `ready`, `done` or `problem`.

| Send | Fields | Ends with |
| --- | --- | --- |
| `hello` | `version`: 1. Must come first. `standalone` (optional): `true` when your app brings its own copy of this command and the person may not have Outrein, so an answer never suggests doing something there. | `hello`, with `version` and `outrein`, the app's version |
| `list` | | `ready`, with `assistants` (`id`, `name`, `about`, `model`), the `model` that answers when no assistant is named, and `voices` (`id`, `name`, `language`). `model` is null when there is none, and `voices` is empty until the natural voice is downloaded in Outrein. |
| `warm` | `assistant` (optional), `voice`: `true` to load the voice too | `done`, once the model is in memory. Its `voice` says whether the voice is ready too. Send it when someone starts talking. |
| `ask` | See below | `text` messages as the answer is written, then `done` |
| `say` | See below | `sound` messages, one for each piece, then `done` |
| `stop` | `of`: the `id` of a `warm`, `ask` or `say` | `done` for the stop, and `done` with `stopped: true` for the request, if it was still going |
| `chats` | `limit` (optional, 1 to 100, default 20), `offset` (optional, default 0) | `ready`, with `chats` newest first and `more` if another page remains |
| `load` | `chat`: the id of a saved companion chat | `done`, with that chat's messages. After this, `ask` may go on with it |

`ask` takes:

| Field | Meaning |
| --- | --- |
| `text` | The question, up to 20,000 bytes |
| `assistant` | An assistant's id or name. Its instructions are used, and its model if that is on this Mac. |
| `job` | Who is speaking and what they are for, up to 2,000 bytes, such as `You are Wren. You help with writing.` |
| `chat` | The chat to go on with, from an earlier `done` or from `chats`. Leave it out to start a new one. A saved chat a companion began can be continued after this command has restarted. |
| `think` | `true` lets the model think first. Off by default, because thinking is silence. The thinking itself is never sent. |
| `save` | `true`, the default, keeps the chat in Outrein, in Recents. With `false` the chat is only in memory and is gone when the command stops. |

The last `done` of an `ask` has `chat`, `saved`, `model` and `stopped`. `model` is null when Outrein answered by itself (see "What needs me?" below). If an answer is stopped partway, the part that was written is kept.

`say` takes:

| Field | Meaning |
| --- | --- |
| `text` | What to say, up to 5,000 bytes. Send plain words, since Markdown would be read out. |
| `voice` | A voice's id or name from `list`, such as `Emma`. Without it, the first one speaks. |
| `speed` | 1 is normal. Between 0.6 and 1.4. |

Each `sound` has the `text` of one piece and its `wav`, a whole WAV file in Base64. Play them in the order they come. A sentence can be sent while the answer is still being written: the voice has an engine of its own, which leaves the graphics chip to the model. So send each sentence as soon as it is complete, and it is said without a gap.

`chats` lists only chats a companion saved (`save` left on). Unsaved chats, and chats begun in the app, are left out. Each item has `id`, `title`, `assistant` (the assistant's id, or null) and `updated`. Chats saved before Outrein marked companion chats are not listed.

`load` returns `chat`, `title`, `assistant`, `updated` and `messages`. Each message has `role` (`user` or `assistant`) and `text`. Thinking is left out.

```json
{"id":1,"type":"hello","version":1}
{"id":1,"type":"hello","version":1,"outrein":"0.8.0"}
{"id":2,"type":"ask","job":"You are Wren. You help with writing.","text":"Is it Tom and I, or Tom and me?"}
{"id":2,"type":"text","text":"Use \"Tom and I\" "}
{"id":2,"type":"text","text":"when you two do something."}
{"id":2,"type":"done","chat":"5f0c…","saved":true,"model":"engine::Qwen3.5-4B","stopped":false}
{"id":3,"type":"say","text":"Use \"Tom and I\" when you two do something.","voice":"Emma"}
{"id":3,"type":"sound","text":"Use \"Tom and I\" when you two do something.","wav":"UklGR…"}
{"id":3,"type":"done","voice":"kokoro:bf_emma"}
{"id":4,"type":"chats","limit":20}
{"id":4,"type":"ready","chats":[{"id":"5f0c…","title":"Is it Tom and I, or Tom and me?","assistant":null,"updated":"2026-12-31T12:00:00+00:00"}],"more":false}
{"id":5,"type":"load","chat":"5f0c…"}
{"id":5,"type":"done","chat":"5f0c…","title":"Is it Tom and I, or Tom and me?","assistant":null,"updated":"2026-12-31T12:00:00+00:00","messages":[{"role":"user","text":"Is it Tom and I, or Tom and me?"},{"role":"assistant","text":"Use \"Tom and I\" when you two do something."}]}
```

## Problems

A `problem` has a `code` to act on and a `message` to show.

| Code | Meaning |
| --- | --- |
| `version` | This Outrein speaks another version, given in `version` |
| `no-model` | There is no chat model on this Mac yet |
| `no-assistant` | No assistant has that id or name |
| `no-chat` | The chat was deleted, was begun elsewhere, was kept differently, or was saved before companion chats were marked. Start a new one. |
| `busy` | The chat is in use in the app right now |
| `no-voice` | The natural voice isn't downloaded, or there is none by that name. Use one of the Mac's own. |
| `loading` | The voice is still loading after eight seconds. It goes on loading, so a later `say` will work. |
| `too-long` | The question, job or speech is too long |
| `no-answer` | The model said nothing |
| `bad-request` | The message can't be read, or `hello` hasn't come yet |
| `failed` | Anything else, such as an engine that wouldn't start |

Within version 1 a message may gain a field, so ignore the ones you don't know. A new message type, such as `chats` or `load`, is a `bad-request` on an older Outrein. Stay on version 1, and treat that `bad-request` as "this Outrein can't list chats yet".

## Good to know

- **"What needs me?"** Roost answers this question, and a few ways to say the same, without a model. The whole message has to be the question, with or without a name before it. The `text` says how many things wait, for which assistants, and what the first three are called. It never has what an assistant asks. With Outrein's window open, this is what Roost shows. Otherwise the tools that are turned on in Roost are asked at that moment, and one that doesn't answer within six seconds is named. If pull requests are turned on in Roost, GitHub is asked through the `gh` command. A saved chat keeps the counts in its words and the names in a step that no cloud model gets. With `standalone`, the answer is that it can't see this.
- **Which model answers.** The assistant's own. Otherwise the one last used in a chat, or else the biggest one here, with the built-in engine's first. Those have to fit in a quarter of this Mac's memory, so the answer starts quickly. If none does, the smallest answers.
- **One at a time.** Questions wait for each other, and so do sentences. Only one companion can be connected at a time. A second one waits five seconds for the first to close, then stops with an error.
- **Its own engine, when it must.** With the built-in engine, the command looks for the one Outrein is already running and answers through that, so a model isn't loaded into memory twice. It never starts or stops that engine itself, only asks it questions. If Outrein isn't open, or its engine isn't running, the command starts one of its own, beside where Outrein's would be. An idle model unloads after ten minutes. Either way, access stays on this Mac: the engine only ever listens on `127.0.0.1`, behind the same random key Outrein wrote for its own use.
- **Saved chats.** A chat kept with `save` is marked as a companion chat. `chats` and `load` show only those. The user's other chats in Outrein stay private to the app. Unsaved chats live only in memory and are never listed.
- **Restoring a backup.** Quit the other app first. Like any `outrein` command, this one holds on to the data folder while it runs.
