# Try Listen on a real call

This is the test from phase 0 of [the plan](../plan-listen.md): does your Mac hear a Zoom and a Meet call well enough to take notes from? It runs in the terminal. There is nothing to see in the app yet.

You need macOS 14.4 or later and about 1 GB for the speech model, which downloads the first time.

Use the **Terminal** app for this. macOS gives these permissions to the terminal the command runs in, and iTerm may never ask for the second one.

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

- **Both sides are there**, under You and Them.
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
