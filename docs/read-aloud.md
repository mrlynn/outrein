# Pip reads aloud

Press **Read aloud** under a reply, and Pip reads it to you. Press **Stop reading** or ⌘. to stop.

![A reply being read](read-aloud/light.webp)

Turn on **Settings › General › Answer aloud when I dictate** to talk back and forth: a question you [dictate](dictation.md) gets its answer read out when it is done. Typed questions stay quiet.

![How Pip sounds, in Settings](read-aloud/settings-dark.webp)

## A natural voice

Under **Settings › General**, press **Get it** beside **Pip's natural voice**. It is [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M), a small open model (Apache 2.0) that sounds like a person. It is one download of about 270 MB from Hugging Face. After that it runs on this Mac, and nothing you hear is sent anywhere.

![The natural voice, offered in Settings](read-aloud/natural-light.webp)

**Best on this Mac** uses it once it is here. Under **Pip's voice** you can pick another: Heart, Bella, Michael, Fenrir and Puck are American; Emma, George and Fable are British. It only speaks English, so it isn't offered when your Mac is set to another language.

It takes about 1 GB of memory while Pip speaks, and gives it back after 10 quiet minutes. The first load can take up to a minute, and happens right after the download. Later, if it isn't loaded within 8 seconds, the Mac's own voice reads that one. If it fails, or takes longer than 20 seconds for a sentence, the Mac's own voice reads on, and Settings says why. **Remove** takes it off the disk.

## The Mac's own voices

Without the natural voice, Pip uses the ones macOS has. The standard ones sound dated. macOS has better ones, free:

1. Open **System Settings › Accessibility › Read & Speak** (**Spoken Content** before macOS 26).
2. Open the system voice's settings and download a voice marked Premium or Enhanced.
3. Come back to Outrein, and choose it under **Pip's voice**.

Apple keeps the Siri voices for itself, so they aren't in the list.

## On your iPhone

The phone app has **Read aloud** too. This Mac makes the natural voice and sends the sound to your phone over their own encrypted link. Without it, the iPhone's own voice speaks. See [mobile/README.md](../mobile/README.md#dictate-and-listen).

## Good to know

- Pip says "the code is on screen" instead of reading code, and does the same for tables and formulas. Links are read by their name.
- Going to another chat, sending a message or starting dictation stops the voice.
- Pip doesn't read while it takes dictation or writes down a call. It would hear itself. Talk with Pip can keep listening while he speaks, with echo cancellation, so you can cut in.

`src-tauri/src/speak.rs` runs the voice and `src/ui/speak.ts` decides what is said. `speak/natural.rs` runs the natural voice in an engine of its own, the same llama.cpp server as chat, and makes each piece while the one before it plays. Previews: `?preview=1#read-aloud` and `#read-aloud-settings`; add `&offer` before the `#` to see it before the download.
