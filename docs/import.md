# Import from ChatGPT or Claude

Bring chats from a ChatGPT or Claude export onto this Mac. Nothing is uploaded.

## In the app

Choose **File › Import from ChatGPT or Claude…**, or the same line in ⌘K, Settings › General, or **Set up later** on Home.

1. Drop the zip, or choose the zip, the extracted folder, or `conversations.json`.
2. Check the preview: which app it came from, how many chats and projects, and the date range.
3. Import everything, or pick chats by title or date. By default they go in a project named **Imported from ChatGPT** or **Imported from Claude**.
4. Watch the progress, then **Open imported chats**.

Imported chats keep their titles, times, and the branch you last saw. You can continue any of them with a model on this Mac. The sidebar marks them quietly with **From ChatGPT** or **From Claude**.

Importing the same export again does not duplicate chats. Each one is keyed by the id from the export.

**Let dreaming learn from this history** is off. Dreaming reads recent chats overnight. Imported chats stay out of that unless you turn the option on.

## What comes across

**ChatGPT.** The export from Settings › Data controls › Export data. Conversations are a tree of versions; Outrein follows the current branch, so the chat matches what you last saw. User and assistant text, markdown and code blocks are kept. System, tool and hidden nodes are skipped. Images and files that are not in the zip become a short placeholder such as `[Image]`. If the image file is in the zip, it is attached.

**Claude.** The zip with `conversations.json`, `projects.json` and `users.json`. Chat names, times, human and assistant text, and the extracted text of attachments are kept. Claude projects become Outrein projects: the name, the description and prompt as instructions, and project docs as project files.

A conversation that cannot be read is named in the summary. The rest still import.

## Command line

```sh
outrein import ~/Downloads/chatgpt-export.zip
outrein import ~/Downloads/claude-export.zip --dry-run
```

`--dry-run` prints the same summary and writes nothing. The command uses the same database as the app.

## Privacy

The export is read on this Mac and written to Outrein's own database. The app does not send it anywhere.
