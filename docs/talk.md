# Talk with Pip

Turn on **Settings › General › Dictation and talking**, then press **Talk with Pip** beside the microphone in the message box. Talk, and pause when you are done. Pip answers aloud and then listens again.

![Pip is listening](talk/listening-light.webp)

It needs macOS 14.4 and the speech model [dictation](dictation.md) uses. Pip's voice and speed are the ones under [Read aloud](read-aloud.md).

If Pip still has the Mac's own voice, a line at the bottom offers the [natural one](read-aloud.md#a-natural-voice).

![Pip offers his natural voice](talk/offer-light.webp)

- **Cut in** by speaking while Pip talks, or by clicking Pip or pressing Space. That stops the answer too, if Pip is still writing it. The words you started with are kept.
- **Mute** closes the microphone. So does 45 seconds without a word, and Pip says so.
- **Type instead** goes back to the same chat. Everything said is in it, like any chat.
- **End**, Escape, or going to another chat closes the microphone and stops the voice. An answer that is being written still finishes in the chat.

![Pip is thinking](talk/thinking-light.webp)

While Pip speaks, the line under him says you can talk to cut in, and the strokes beside him follow your microphone. That open microphone does not stop him answering. **Settings › General › Cut in by speaking** turns that off. If this Mac can't cancel the echo of his voice, Talk with Pip takes turns as before.

![Pip is speaking, and still listening](talk/hearing-light.webp)

![Cut in by speaking, in Settings](talk/barge-settings-light.webp)

## Your voice can't approve anything

![Pip asks for a click](talk/asking-dark.webp)

When Pip wants to do something that needs a yes, the same card as in the chat comes up and waits for a click. Anyone in the room can say "yes", and so can a video. While it waits, the microphone is closed, and Space presses nothing on it, in case you were about to cut in. A spoken cut-in never allows or denies anything.

Plans and edits to review are read in the chat; Pip offers to take you there.

## Good to know

- Unlike dictation, your words are sent as soon as you pause, for about a second.
- While Pip thinks, the microphone is closed. While he speaks, it stays open if cut-in is on, with echo cancellation so he doesn't write down his own voice. A cough or a short noise doesn't stop him.
- Pip is told that you are talking, so he keeps it short. With a cloud model, the written words go to that provider as in any chat. The sound never does.
- While he thinks, Pip rocks on his branch, a ripple runs out from him, and the line below says what he is doing and for how long: writing down what you said, reading your question, or the file he is looking at.
- The model starts loading when you open the screen, so your first words cover some of that wait. The natural voice loads then too. Pip answers without thinking first, unless you turned thinking on for that model.
- Pip starts speaking once his first sentence is written, so a fast model makes for a better conversation.

## How it works

`src/ui/talkTurn.ts` decides whose turn it is, with no microphone in it. `src/ui/talk.ts` carries that out. Dictation is `listen/dictate.rs`, where `hands_free` ends a turn at a pause. Cut-in uses a second capture, `listen/echo.rs`: macOS voice processing on `AVAudioEngine`, which the ordinary Core Audio tap in `listen/macos.rs` does not have. `listen/barge.rs` decides when speech is a cut-in, and keeps the last second of sound so the first word isn't lost. The voice is `speak.rs`, one sentence at a time. The next sentence is made while one is said. Previews: `?preview=1#talk-listening`, `#talk-thinking`, `#talk-speaking`, `#talk-hearing`, `#talk-asking`, `#talk-muted`, `#read-aloud-settings`.
