# Meetings

**Library › Meetings** lists every call Pip has listened to, newest first. Calls from before this page are there too. When a call ends, Pip writes its notes.

![The Meetings page](meetings/meetings-light.webp)

## Getting a meeting in

- **Listen to a call** on Home, while you're on one. See [Try Listen](listen/try-it.md).
- **Paste a link** to a Google Meet, Zoom or Teams call in any chat, and Pip offers to sit in on it. See [Send Pip to a call](listen/send-pip.md).

## The notes

![A meeting and its notes](meetings/notes-light.webp)

The notes start by themselves when a call ends, with the model the call's chat uses. They say what the call came to, what was **Decided**, the **Follow-ups** and what is **Still open**.

- **Every line has its time.** Click it to see the moment in the transcript. A line that says **check this** has none, because the time the model gave isn't in the transcript.
- **Follow-ups** say who does it, or **No owner named**. Yours, from every call, are at the top of the Meetings page until you tick them off. Pip knows which are yours when others use your name if it is in **Settings › Memory**.
- **Edit** changes any line. **Copy notes** copies them as Markdown. **Write them again** starts over, and asks first if you changed or ticked anything.
- **The title** comes from the notes, unless you named the call yourself.

A long call is read in parts that fit the model, cut where people paused. The page says which part Pip is on. Your chats and calls go first, and you can stop the notes in Activity. If you quit, Pip goes on from the last finished part next time.

Notes are only written by themselves with a model on this Mac. When the call's model runs somewhere else, nothing is sent until you say so on the meeting's page.

Calls from before this have a **Write the notes** button, and **Write them all** does them in one go. A small model can still miss something or get it wrong, so check what matters against the transcript.

## Finding one

Type in the search box to look through the notes and everything that was said. Each result shows the lines that match, with who said them and when. Click a line to open the call at that moment.

![A search for a word](meetings/search-light.webp)

The chips beside the search box narrow the list by person, project or time. A person is listed once you have named their voice: click **Speaker 1** in a transcript and type who it is.

**Search** in the sidebar (⇧⌘F) looks in calls as well, under **Said in meetings**.

## One meeting

A meeting opens with its transcript beside it. Ask about it underneath, as in any chat. The model reads the notes with the transcript, so it still knows the middle of a call that is too long for it.

The **···** menu on the Meetings page renames a meeting, moves it to a project or deletes it. Deleting one takes its transcript, its notes and everything you asked about it.

While Pip is listening, the call is also in Recents. Once it ends it is only under Meetings, unless you pin it.

## What is kept

Only the words, in the app's database on this Mac. The sound isn't kept, and Sleep doesn't read calls. See [Listen: how to try it](listen/try-it.md) for how a call is written down.

The list and the search are in `src-tauri/src/listen/library.rs`. The notes are kept by `listen/notes.rs` (migration v56) and written by `listen/scribe.rs`. The screens are `src/components/MeetingsView.tsx` and `MeetingNotes.tsx`. Previews: `?preview=1#meetings`, `#meetings-search`, `#listen-notes` and `#meetings-empty`.
