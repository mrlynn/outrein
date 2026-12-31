# Talk with Pip

Turn on **Settings › General › Dictation and talking**, then press **Talk with Pip** beside the microphone in the message box. Talk, and pause when you are done. Pip answers aloud and then listens again.

![Pip is listening](talk/listening-light.webp)

It needs macOS 14.4 and the speech model [dictation](dictation.md) uses. Pip's voice and speed are the ones under [Read aloud](read-aloud.md).

If Pip still has the Mac's own voice, a line at the bottom offers the [natural one](read-aloud.md#a-natural-voice).

![Pip offers his natural voice](talk/offer-light.webp)

- **Cut in** by clicking Pip or pressing Space. That stops the answer too, if Pip is still writing it.
- **Mute** closes the microphone. So does 45 seconds without a word, and Pip says so.
- **I didn't catch that** means Pip heard sound but no words. After three in a row he closes the microphone and names the one he was using. Move closer to it, or choose another in **System Settings › Sound**. He uses the microphone of the Mac that Outrein runs on, so with screen sharing he can't hear you in another room.

![Pip heard sound but no words](talk/missed-light.webp)

- **Type instead** goes back to the same chat. Everything said is in it, like any chat.
- **End**, Escape, or going to another chat closes the microphone and stops the voice. An answer that is being written still finishes in the chat.

![Pip is thinking](talk/thinking-light.webp)

## Your voice can't approve anything

![Pip asks for a click](talk/asking-dark.webp)

When Pip wants to do something that needs a yes, the same card as in the chat comes up and waits for a click. Anyone in the room can say "yes", and so can a video. While it waits, the microphone is closed, and Space presses nothing on it, in case you were about to cut in.

Plans and edits to review are read in the chat; Pip offers to take you there.

## Good to know

- Unlike dictation, your words are sent as soon as you pause, for about a second.
- Pip and you take turns. The microphone is closed while he thinks and speaks, so he never hears himself. That is also why you can't cut in by talking.
- Pip is told that you are talking, so he keeps it short. With a cloud model, the written words go to that provider as in any chat. The sound never does.
- While he thinks, Pip rocks on his branch, a ripple runs out from him, and the line below says what he is doing and for how long: writing down what you said, reading your question, or the file he is looking at.
- The model starts loading when you open the screen, so your first words cover some of that wait. The natural voice loads then too. Pip answers without thinking first, unless you turned thinking on for that model.
- Pip starts speaking once his first sentence is written, so a fast model makes for a better conversation.

## How it works

`src/ui/talk.ts` decides whose turn it is. It uses the microphone of `listen/dictate.rs`, where `hands_free` ends a turn at a pause, and the voice of `speak.rs`, one sentence at a time. The next sentence is made while one is said. Previews: `?preview=1#talk-listening`, `#talk-missed`, `#talk-unheard`, `#talk-thinking`, `#talk-speaking`, `#talk-asking`, `#talk-muted`.
