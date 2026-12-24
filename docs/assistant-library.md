# An assistant's library

Each assistant has files of its own. You add things that show how you want the work done, and it can keep things it will need again.

"Training" here means reference material the assistant reads. No model is changed, so it works at once, with any model, and taking a file out undoes it.

![Wren's library](assistant-library/library-light.webp)

## Where to find it

- The assistant sheet, under **Library**
- The assistant's name in the message box, then "Wren's library…"
- ⌘K, "Wren's Library"

## How a file is used

| | When | Good for |
| --- | --- | --- |
| **Every message** | Its text is always in front of the model | A style guide, a short list of rules |
| **When needed** | It is named to the model, which searches or opens it | A long PDF, a price list, past work |
| **To hand over** | It can't be read, but can be copied into a chat's folder | A logo, a picture, a template in another format |

A new file of up to 6,000 characters starts as "Every message", until those add up to 12,000. Everything else starts as "When needed". What the assistant keeps itself always starts as "When needed".

Files read with every message share a tenth of the model's context window, up to 8,000 tokens. One that doesn't fit is looked up instead, and the sheet says so.

Where the assistant has no tools (the ⌥Space panel, the try-out, and chats with tools off), it gets its "Every message" files and up to four passages from the others that match the last message.

## What the assistant can do

| Tool | What it does | Asks first |
| --- | --- | --- |
| `library_search`, `library_read` | Find and read. The same tools cover the project's library, if the assistant may read files | No |
| `library_save` | Keep text, or a file from the chat's folder | Yes |
| `library_copy` | Put a file in the chat's folder. Never replaces one. Comes with "Change files" | Yes |

An assistant can always read its own library, even with "Read files" off. It can't change a file you gave it, and it never sees another assistant's library. Pip has none. Assistants made before this get `library_save` if they could read a project's library, and `library_copy` if they could write files.

## Where it is kept

```text
<data folder>/assistants/<assistant id>/files/        the files
<data folder>/assistants/<assistant id>/library.json  who added each, notes, how it is used
<data folder>/assistants/<assistant id>/text/         text read out of PDFs
```

The folder is the truth: put a file in `files/` with Finder and it joins the library. Backups include the folder. Deleting the assistant deletes it, and the sheet says how many files that is.

Limits: 200 files, 32 MB each, and the first 200,000 characters of a file's text.

## Not there yet

- Models that can see pictures don't see the ones in a library. Attach the picture to a message for that.
- Scanned PDFs have no text to read, so they can only be handed over.
- Search matches words, not meaning.

## Code

`src-tauri/src/shelf.rs` (files and prompt), `library.rs` (search and read), `src/components/AssistantLibrary.tsx`. Previews: `?preview=1&sheet=wren&tab=library#home` and `?preview=1#library-keep`.
