# Pip reads aloud

Press **Read aloud** under a reply, and Pip reads it to you. Press **Stop reading** or ⌘. to stop.

![A reply being read](read-aloud/light.webp)

Turn on **Settings › General › Answer aloud when I dictate** to talk back and forth: a question you [dictate](dictation.md) gets its answer read out when it is done. Typed questions stay quiet.

![How Pip sounds, in Settings](read-aloud/settings-dark.webp)

## A better voice

Pip uses the voices macOS already has, so nothing is downloaded by Outrein and nothing leaves the Mac. The standard ones sound dated. macOS has much better ones, free:

1. Open **System Settings › Accessibility › Read & Speak** (**Spoken Content** before macOS 26).
2. Open the system voice's settings and download a voice marked Premium or Enhanced.
3. Come back to Outrein. **Best on this Mac** picks it up by itself, or choose it under **Pip's voice**.

Apple keeps the Siri voices for itself, so they aren't in the list.

## Good to know

- Pip says "the code is on screen" instead of reading code, and does the same for tables and formulas. Links are read by their name.
- Going to another chat, sending a message or starting dictation stops the voice.
- Pip doesn't read while it takes dictation or writes down a call. It would hear itself.

`src-tauri/src/speak.rs` runs the voice and `src/ui/speak.ts` decides what is said. Previews: `?preview=1#read-aloud` and `#read-aloud-settings`.
