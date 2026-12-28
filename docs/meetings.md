# Meetings

**Library › Meetings** lists every call Pip has listened to, newest first. Calls from before this page are there too.

![The Meetings page](meetings/meetings-light.webp)

## Finding one

Type in the search box to look through everything that was said. Each result shows the lines that match, with who said them and when. Click a line to open the call at that moment.

![A search for a word](meetings/search-light.webp)

The chips beside the search box narrow the list by person, project or time. A person is listed once you have named their voice: click **Speaker 1** in a transcript and type who it is.

**Search** in the sidebar (⇧⌘F) looks in calls as well, under **Said in meetings**.

## One meeting

A meeting opens with its transcript beside it. Ask about the call underneath, as in any chat.

The **···** menu on the Meetings page renames a meeting, moves it to a project or deletes it. Deleting one takes its transcript and everything you asked about it.

While Pip is listening, the call is also in Recents. Once it ends it is only under Meetings, unless you pin it.

## What is kept

Only the words, in the app's database on this Mac. The sound isn't kept, and Sleep doesn't read calls. See [Listen: how to try it](listen/try-it.md) for how a call is written down.

The code is `src-tauri/src/listen/library.rs` (the list and the search, over an index from migration v55), `src/ui/meetings.ts` and `src/components/MeetingsView.tsx`. Previews: `?preview=1#meetings`, `#meetings-search` and `#meetings-empty`.
