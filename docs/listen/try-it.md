# Try Listen on a real call

You need macOS 14.4 or later and about 1.1 GB for two models: one for the words, one to tell people apart. Pip asks for them the first time.

## In the app

1. Join the call, and tell the others you're writing it down. In some places you need their yes.
2. Choose **Listen to a call** on Home, in ⌘K or in the menu bar. The app that is on a call is already picked. The first time, press **Download** and wait for the two models. Then check the microphone, and press **Start listening**.
3. macOS asks two questions the first time, for the microphone and for recording sound. Allow both.
4. Lines appear a second or two after somebody pauses. Ask about the call in the chat whenever you like.
5. With several people on the other side, lines say Speaker 1, Speaker 2 and so on. Click one to give it a name; it changes on every line and in the notes.
6. A recording or a webinar works too. With no call on, Pip listens to everything this Mac plays until an app starts a call, so stop your music first.
7. Press **Stop**. Pip writes the [notes](../meetings.md#the-notes) by itself. Leaving the call stops it too, after a minute.

A copy of Outrein you built yourself is a new app to macOS after each build, so it can ask again. In `npm run tauri dev` the questions may come in the terminal's name.

The rest of this page is the same thing in the terminal, which can also keep the sound to measure speech models with. Use the **Terminal** app for it: macOS gives the permissions to the terminal the command runs in, and iTerm may never ask for the second one.

## 1. Settle the permissions first

```sh
outrein listen --check
```

It plays one sentence and listens for it. macOS asks two questions, for the microphone and for recording sound. Choose Allow for both. It ends with `"passed":true` when both work.

Look at the microphone it names. If your call app uses another one, add part of its name to every command, for example `--mic shure`.

## 2. A Zoom call

Tell the others you're writing the call down. In some places you need their yes.

Wear headphones the first time. Start the call, then:

```sh
outrein listen --app zoom -o zoom.md --keep-audio zoom-audio
```

Lines appear a second or two after somebody pauses. Press Ctrl-C once when the call is over. You get a report, `zoom.md` with the transcript, and the sound in `zoom-audio`.

## 3. A Meet call

```sh
outrein listen --app chrome -o meet.md --keep-audio meet-audio
```

Use `--app safari` in Safari, or `--app meet` for any browser. It hears every tab of that browser, so stop your music.

## What to look at

- **Both sides are there**, under You, and Speaker 1, Speaker 2 and so on (Them, if it isn't clear who spoke).
- **Which words are wrong.** Names and product words matter most. The sound files let us count, and try other speech models on the same call.
- **`usualWait` and `longestWait`** in the report: seconds from the end of a sentence to its line. If they grow during the call, the Mac isn't keeping up. Try one call with your chat model busy.
- **`echoes`**, if you try it on speakers: your microphone hears the others, and copies of their lines are dropped.

The words and the sound never leave your Mac. Delete the audio folders when you're done; nothing else deletes them.

## When something is off

| What you see | What to do |
| --- | --- |
| "only silence arrives" | System Settings › Privacy & Security › Screen & System Audio Recording, and allow Terminal under System Audio Recording Only |
| "The microphone gives only silence" | The same place, under Microphone. Or it is muted, or the wrong one: use `--mic` |
| "Waiting for Zoom to open its sound" | `outrein listen --list` shows which programs use sound. Pass one of those ids to `--app`, or use `--app everything` |
