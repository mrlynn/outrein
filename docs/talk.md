# Talk with Pip

Turn on **Settings › General › Dictation and talking**, then press **Talk with Pip** beside the microphone in the message box. Talk, and pause when you are done. Pip answers aloud and then listens again.

![Pip is listening](talk/listening-light.webp)

It needs macOS 14.4 and the speech model [dictation](dictation.md) uses. Pip's voice and speed are the ones under [Read aloud](read-aloud.md).

If Pip still has the Mac's own voice, a line at the bottom offers the [natural one](read-aloud.md#a-natural-voice).

![Pip offers his natural voice](talk/offer-light.webp)

- **Cut in** by speaking while Pip talks, or by clicking Pip or pressing Space. That stops the answer too, if Pip is still writing it. The words you started with are kept. A cough, a door, music or a voice across the room only lowers Pip's voice for a moment. He stops when you are clearly speaking. If that turn has no usable words, he says "Sorry, go ahead" and listens again.
- **Mute** closes the microphone. So does 45 seconds without a word, and Pip says so.
- **Type instead** goes back to the same chat. Everything said is in it, like any chat.
- **End**, Escape, or going to another chat closes the microphone and stops the voice. An answer that is being written still finishes in the chat.

![Pip is thinking](talk/thinking-light.webp)

While Pip speaks, the line under him says you can talk to cut in, and the strokes beside him follow your microphone. That open microphone does not stop him answering. If something in the room might be speech, Pip gets quieter and the line says **Listening…**. If it wasn't you, his voice comes back. **Settings › General › Cut in by speaking** turns cut-in off. **Cut-in sensitivity** starts on Low, so a noisy room is less likely to stop him. If this Mac can't cancel the echo of his voice, Talk with Pip takes turns as before.

![Pip is speaking, and still listening](talk/hearing-light.webp)

![Pip is quieter, listening for a cut-in](talk/ducked-light.webp)

![Cut in by speaking, and cut-in sensitivity, in Settings](talk/barge-settings-light.webp)

## Two stages

**Settings › General › Voice model** is **Auto** unless you change it.

- A small model answers small talk, clarifying questions and other chat. Auto uses Qwen2.5 0.5B Instruct on a Mac with about 24 GB, and Qwen2.5 3B Instruct on 32 GB and up, where the first sentence still arrives in under half a second on the processor. The 3B file is about 2.0 GB on disk and about 4 GB once loaded. Settings can also pick 0.5B, 1.5B or 3B. The chosen model is downloaded the first time Talk needs it and stays warm while Talk is open. Cheap rules decide chat from work; only an unsure turn asks the small model.
- When the turn needs tools, files, research, code or long reasoning, Pip says a short acknowledgement and the chat model does the work. The acknowledgements are **On it.**, **Sure, working on it.** and **Give me a moment.**, rotated so the same line is not said every time. Those lines, and the other fixed Talk lines, are made ahead in Pip's current voice and start in about a tenth of a second. A new voice or speed makes them again. The full result goes on screen. Pip then speaks a short summary.
- While that work runs, you can keep talking. Chat is answered, a new task waits until this one finishes, **stop** ends the work, and **also …** waits the same way.
- **Off** sends every spoken turn through the chat model, as before.

On a Mac with 16 GB or less, Auto keeps one model: short replies from the chat model, and a canned acknowledgement while work runs. The voice model can still sit beside a larger one on a Mac with more memory. It runs on the processor, in an engine of its own, so Ollama, LM Studio and the built-in engine can keep the chat model loaded. If that second engine cannot start, Talk falls back to one model.

![Pip is working, and still listening](talk/working-light.webp)

![Voice model, in Settings](talk/voice-settings-light.webp)

## Your voice can't approve anything

![Pip asks for a click](talk/asking-dark.webp)

When Pip wants to do something that needs a yes, the same card as in the chat comes up and waits for a click. Anyone in the room can say "yes", and so can a video. While it waits, the microphone is closed, and Space presses nothing on it, in case you were about to cut in. A spoken cut-in never allows or denies anything.

Plans and edits to review are read in the chat; Pip offers to take you there.

## Good to know

- Unlike dictation, your words are sent as soon as you pause, for about a second.
- While Pip answers chat, the microphone stays open if cut-in is on. While the chat model works, two-stage Talk keeps listening so you can speak again. A cough, a click, music or a far voice doesn't stop him. After a real cut-in, the chat keeps what he had already said, marked interrupted, and your words are the next turn. Talk keeps listening.
- Pip is told that you are talking, so he keeps it short. With a cloud model, the written words go to that provider as in any chat. The sound never does.
- While he thinks, Pip rocks on his branch, a ripple runs out from him, and the line below says what he is doing and for how long: writing down what you said, reading your question, or the file he is looking at.
- The chat model starts loading when you open the screen, so your first words cover some of that wait. The voice model loads then too, once it is on this Mac. The natural voice loads then as well, and the fixed Talk lines are made in the voice chosen now. Pip answers without thinking first, unless you turned thinking on for that model.
- Pip starts speaking on the first clause or finished sentence as it is written, so a fast model makes for a better conversation.
- **Settings › General › Show response timing** puts a small line in Talk with the wait from the pause to the first sound. Click it for each stage: writing the words down, the routing decision, the models, prompt processing, and the voice. The same line is written to the Talk timing log.

![Talk showing the wait to the first sound](talk/timing-light.webp)

## How it works

`src/ui/talkTurn.ts` decides whose turn it is, with no microphone in it. `src/ui/talkRoute.ts` and `src/ui/talkStage.ts` decide chat, work, stop and queued tasks. `src/ui/talk.ts` carries that out. The voice model is `src-tauri/src/talkvoice.rs`. Dictation is `listen/dictate.rs`, where `hands_free` ends a turn at a pause. Cut-in uses a second capture, `listen/echo.rs`: macOS voice processing on `AVAudioEngine`, which the ordinary Core Audio tap in `listen/macos.rs` does not have. `listen/barge.rs` decides when speech is a cut-in: possible speech ducks the voice, confirmed speech stops it, and a false alarm restores it. It keeps the last second of sound so the first word isn't lost. The voice is `speak.rs`, one sentence at a time. The next sentence is made while one is said. Previews: `?preview=1#talk-listening`, `#talk-thinking`, `#talk-speaking`, `#talk-hearing`, `#talk-ducked`, `#talk-working`, `#talk-asking`, `#talk-muted`, `#talk-voice-settings`, `#talk-timing`, `#read-aloud-settings`.
