# Dictation

Say a prompt instead of typing it. Pip writes the words into the message box, and you read them, change them and send them. Nothing is sent by itself.

This is an early version, off until you turn it on. It needs macOS 14.4 or later and the same speech model as [Listen](listen/try-it.md), about 1 GB, once.

![Dictating into a chat](dictation/light.webp)

## Try it

1. Turn on **Settings › General › Dictation and talking**.
2. Press the microphone beside Send, or ⇧⌘D. The first time, download the speech model.
3. macOS asks once about the microphone. Allow it.
4. Talk. Press **Done** or ⇧⌘D again, and the words appear where your caret was. ⌘Z takes them out again.

**Cancel**, or Escape in the message box, throws away what you said.

## Good to know

- You can start talking as soon as it says "Pip is listening". The model loads meanwhile.
- It ends by itself after two minutes and keeps what you said.
- In another app, a small panel floats over your windows with the time, **Done** and **Cancel**. If macOS can't show it, for example when the screen locks, the microphone closes and what you said so far is kept.
- Going to another chat or page throws the dictation away, and Pip says so. Words never land in a chat they weren't meant for.
- Dictation and calls take turns. While Pip writes down a call, there is no dictation.
- The model gets a short fixed list of technical words to help with spelling. Nothing from your files or chats is in it.
- The sound stays in memory on this Mac and is dropped when the dictation ends.
- The model stays loaded for two minutes afterwards, so the next dictation is quicker. Then its memory is free again.

## How it works

`src-tauri/src/listen/dictate.rs` runs it, with Listen's microphone (`macos.rs`), pause cutter (`sound.rs`) and speech engine (`ears.rs`). `panel.rs` is the floating panel, and `<data>/speech/in-use.lock` keeps two programs from using the engine at once. In the window, `src/ui/dictation.ts` ties each dictation to one chat, and `src/components/Dictation.tsx` is what you see. Previews: `?preview=1#dictation` and `#dictation-model`.
