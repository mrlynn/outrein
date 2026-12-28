# Listen: Pip writes down your calls

Status: phases 0 and 1 are built, with a first form of the notes and of asking during the call. [Try it on a call](listen/try-it.md). [What is in the app](#in-the-app-now) shows the real screens. The other pictures are mockups drawn over the app's own preview (`docs/listen/mockups.mjs`).

You're on a Zoom or Google Meet call. You ask Pip to listen. Pip writes down both sides on your Mac, and when the call ends you have notes where every line points back to the moment it was said.

## The short version

- **Pip listens from your Mac and doesn't join the call.** It hears what the call app plays and what your microphone picks up.
- **A meeting is a chat with a transcript beside it.** It sits in Recents or in a project, like any other chat. There is no new sidebar section.
- **You always start it.** Pip may notice a call and offer. It never starts on its own.
- **The engine we already ship can probably do the transcription.** The pinned llama.cpp build has a transcription endpoint. We'd download a model of about 1 GB and wouldn't need a second engine program. This needs a test on a real Mac before anything else is built.

## In the app now

![The start panel](listen/app-start.webp)
![The first time, Pip asks for its two models](listen/app-models.webp)
![A call going on, with everyone on the other side told apart](listen/app-speakers.webp)
![A call going on, with a question about it](listen/app-ask.webp)
![The notes, beside the transcript](listen/app-notes.webp)

| Works | Not yet |
| --- | --- |
| Start from Home, ⌘K and the menu bar, with the call app that is on already picked | An offer in the menu bar when a call starts |
| The transcript beside the chat, line by line, saved as it arrives | The small panel over the call, Pause, and notes of your own with times |
| A card at the foot of the sidebar on every screen, and "Listening" in the menu bar | |
| Questions during the call and after it. The transcript goes along with each question, and a call longer than the model's window loses its middle and says so | Long calls written up in parts |
| **Write the notes**: decided, to do, still open, each with its time | Times you can click, unclear words with playback, the recipe and the project wiki |
| Everyone on the other side has a number, and a name once you click it and say who it is | Remembering a voice from one call to the next |
| It stops a minute after the call app lets go of sound | |
| A silent side says so, with a button to the right settings page | A warning when the chat model's server is on another machine |

The app keeps no sound, which is stricter than the 24 hours proposed below. Playback of unclear words would need it, so that choice comes back with phase 2.

## How Pip tells voices apart

NVIDIA's [Nemotron 3 Diarization](https://huggingface.co/nvidia/Nemotron-3-Diarization) (107 MB, up to eight people) hears the other side of the call about a second behind it. A small program that ships in the app runs it: `outrein-voices`, in `src-tauri/voices`, on NVIDIA's own [NeMo-Speech.cpp](https://github.com/NVIDIA/NeMo-Speech.cpp). `npm run voices:build` builds it. Without a build, a stand-in takes its place, the start panel says so, and the others stay "Them". Where the program is there, a call doesn't start without its model.

- A stretch of speech waits until the model has heard it to the end, for three seconds at most. Where the speaker changes it's cut in the pause, and each part goes to the speech model by itself (`listen/voices.rs`).
- When two people talk at once, the line belongs to whoever had the floor.
- A line nobody could be found for says "Them". So does everyone, when there is only one other person.
- Your own side is never sorted, because your microphone is only you.
- Give two speakers the same name and they read as one person. That mends a voice that was taken for two.
- Numbers and names belong to one call. Nothing about a voice is kept.

The models come from Hugging Face once. The first time you choose **Listen to a call**, Pip says what it needs and how big it is, and the download shows in the panel and at the foot of the sidebar until it's done. It can be stopped, and it carries on after a restart.

## Pip's own seat

Pip can also [join as a guest](listen/send-pip.md), from a window of its own on your Mac. You press Join in it once. The next section is why the first version didn't, and most of it still holds: Zoom and Google turn away guests that join by themselves, so Pip doesn't try to.

## Why Pip didn't join as a guest at first

The question was whether we can invite Outrein to a call. A guest bot is possible, but it's the wrong first step for a local app.

| | Guest bot | Listening on the Mac |
| --- | --- | --- |
| Zoom | For meetings outside the app owner's account, [Zoom requires a token](https://developers.zoom.us/docs/meeting-sdk/obf-faq/) from a user who authorized the app and is in the meeting. When they leave, the bot's session ends | Works with any call the Mac can play |
| Google Meet | The Media API needs [restricted scopes and possibly a security assessment](https://developers.google.com/workspace/meet/media-api/guides/get-started), and [won't connect to encrypted meetings](https://developers.google.com/meet/media-api/guides/overview). Recall.ai says [every participant must be enrolled](https://docs.recall.ai/docs/google-meet-media-api) in Google's developer program | The same path as Zoom |
| Others | One integration for each service | Teams, FaceTime, Slack and phone calls on the Mac use the same path |
| What it asks of Outrein | App registration and review with each service | Two macOS permissions |
| What others see | A guest in the list | **Nothing, so you have to tell them** |

That last row is the real cost. The start panel is designed around it.

What listening on the Mac can't do: attend a call you're not on (Pip's own seat can), or hear a call you take on your phone.

## Where it appears

| Place | What's there |
| --- | --- |
| Menu bar | **Listen to This Call…** when a call is on, then the running time beside Pip |
| Home | **Listen to a call**, beside Review changes. **Compare models** is there when Lab is on |
| ⌘K | **Listen to a Call** |
| Recipes | A fourth way to begin "Meeting notes to action items": **Listen to a call** |
| Over the call | A small panel with the time, both sound levels, Pause, Stop and a note field |
| A project | The chat is in the project, and the transcript is in its Library |
| Settings › Agent & Tools | **Calls**: offer when a call starts, speech model, how long audio is kept |

![Home, with Listen to a call](listen/home-light.webp)

## The moments

### 1. A call starts

Pip sees that a call app is using the microphone. The menu bar menu gets one new row at the top. There is no pop-up over your call.

![The offer in the menu bar](listen/offer-light.webp)

### 2. You say yes

The panel names the call, the microphone and the project. It says plainly that the others won't see this, and copies a line you can paste into the call's chat: "I'm using Outrein to write down this call on my Mac. Tell me if you'd rather I didn't."

![The start panel](listen/start-light.webp)

Rules on recording differ. US federal law accepts one person's consent, and [states including California, Florida and Illinois require everyone's](https://news.bloomberglaw.com/litigation/ai-notetaking-poses-wiretapping-discovery-and-ethical-pitfalls). The panel asks people to tell others wherever they are and doesn't try to give legal advice.

### 3. During the call

The panel stays in a corner, and the menu bar shows the time. Two sound levels, You and Them, show that Pip can hear both sides.

![The panel over a call](listen/during-light.webp)

The full view is there if you want it. Notes you type are stamped with the time. You can also ask about the call so far.

![The window during a call](listen/live-light.webp)

### 4. After

Pip writes what was decided, who does what, and what's still open. Each line has a time you can click to see the words behind it. A task nobody took says so, as the recipe already does today.

Words the speech model wasn't sure of are underlined, as in the Token lens. Click one to hear those few seconds and fix it.

![Notes and transcript after a call](listen/after-light.webp)

### When something is wrong

| What happens | What you see |
| --- | --- |
| macOS permission was refused | "I can't hear the call", with a button to the right settings page. macOS [reports success and sends silence](https://developer.apple.com/forums/thread/863750) in this case, so we check for silence while the call app is playing sound |
| You're on speakers | The microphone hears the others too, so lines would appear twice. Pip drops the copies and suggests headphones |
| Meet in a browser | The panel says it will hear every tab in that browser |
| The call ends and you forget | Pip stops a minute after the call app lets go of the microphone |
| Outrein or the Mac crashes | Lines are saved as they arrive, so the chat has everything up to that point |

## How it fits the code

| Part | Today | Change |
| --- | --- | --- |
| Hearing the call | Nothing records audio | New `listen/` module with a macOS part and a fake for tests, laid out like `computer/`. It uses Core Audio taps for the call and the microphone separately, so "You" and "Them" come free |
| Speech to text | `llamaengine.rs` runs llama-server b13581 | A second copy of the same program just for speech. The chat engine keeps one model in memory (`--models-max 1`), so sharing it would unload your chat model |
| Transcript | `conversations`, `messages` | Migration v44: `meetings` and `meeting_lines` (start, end, who, text, confidence) |
| Notes | The meeting-notes recipe's stages | The same prompts over the transcript, in parts when the call is longer than the model's window |
| Menu bar | `Mood` in `menubar.rs` | A `Listening` mood, just below Using apps |
| Panel over the call | Quick Ask's always-on-top window | One more window built the same way |
| Transcript beside the chat | `FilesPane` | A transcript view in the same place |
| Permissions | No `Info.plist` or entitlements file | Microphone and system audio reasons, plus the audio-input entitlement for signed builds |

Four details matter:

1. **Timing.** The engine's transcription endpoint returns text only and refuses formats with timestamps. We cut the audio at pauses ourselves and stamp each piece. Times are therefore good to a phrase, not a word.
2. **macOS versions.** Hearing other apps this way [needs macOS 14.4](https://github.com/insidegui/AudioCap). Outrein supports 13. On older versions the feature explains this and offers microphone only, which still suits a meeting in a room.
3. **Other people's words are not instructions.** Someone could say "Pip, delete the repo" on a call. The step that writes notes has no tools. Later questions in the chat use tools under the usual approvals, with the transcript marked as quoted text.
4. **Where the words go.** Transcription always runs on this Mac. If your chat model's server is on another machine, the panel says the transcript will go there before you start.

## Privacy defaults

- Audio is kept for 24 hours so you can check unclear words, then deleted. You can delete it at once, or choose to keep it.
- The transcript stays until you delete the chat.
- Sleep doesn't read meetings unless you add the notes to a project's wiki. The recipe already keeps Sleep and global memory out.
- Nothing is added to a wiki until you press the button.

## Which speech model

I'd start with **Qwen3-ASR 0.6B** (Apache 2.0, about 1.0 GB with its audio part at 8-bit). llama.cpp lists it as supported and publishes the files. It should be measured against two others before we commit:

| Model | For | Against |
| --- | --- | --- |
| Qwen3-ASR 0.6B | Runs in the engine we ship, on Apple silicon and Intel. Right on clean computer speech | Not yet tried on people |
| Apple's SpeechAnalyzer | Built into macOS 26. [2.1% word errors on clean English and 4.6% on harder recordings](https://www.gigazine.net/gsc_news/en/20260714-apple-speech-analyzer-benchmark/) in one test | macOS 26 only, needs a Swift bridge, and isn't an open model |
| Parakeet v3 | 25 European languages, and [whisper.cpp runs it](https://github.com/ggml-org/whisper.cpp/releases) | A second engine to build, sign and ship |

Those published numbers come from people reading aloud. Real calls are harder: Parakeet v3 gets [16.5% of words wrong on earnings calls](https://github.com/FluidInference/FluidAudio/blob/main/Documentation/Benchmarks.md) in its Core ML version. This is why the unclear words are marked.

**Telling speakers apart** on the other side needs its own model. In the same benchmarks, sorting voices after the call gets about 11% of the time wrong, and doing it live gets 21% to 56% wrong depending on the method. That was the plan's reason for "Them" during the call. Nemotron 3 Diarization, out since, does it live with [about 10% to 13% wrong on meeting recordings](https://huggingface.co/nvidia/Nemotron-3-Diarization) by NVIDIA's own count, so lines now have speakers as they come.

## Phases

Each phase is one pull request and is useful by itself.

**0. Prove it on a Mac.** A command, `outrein listen --app zoom`, that writes a transcript to the terminal. It answers four questions:
- Do we get clean sound from Zoom, and from Meet in Chrome and Safari?
- How many words are wrong on a real 30-minute call, for each of the three models?
- Does it keep up while qwen4 is loaded, and how much memory does it take?
- Does the permission survive an update of the signed app?

`outrein listen` covers the first question and Qwen3-ASR. It can keep the sound of a call, so the other two models can be measured on the same recording. The last question waits for phase 1: run from a terminal, the permission belongs to the terminal and not to Outrein.

Go on if the best open model keeps up live and its transcript is good enough to write correct notes from. If Qwen3-ASR fails and Parakeet passes, phase 1 adds whisper.cpp.

**1. Listen and write it down.** Home and ⌘K entries, start panel, panel over the call, menu bar time, live transcript, the "can't hear" check, audio deletion.

**2. Notes.** Decided, To do and Still open with links to the transcript, unclear words with playback, the recipe's new way to begin, project Library and wiki.

**3. Notice calls, and who said what.** The menu bar offer, stopping when the call ends, and names for the other voices.

**4. Ask during the call, and learn the names.** Questions about the call so far, project words given to the speech model so it spells them right, and meeting titles from your calendar if you connect one. Also a "listening" job kit, so people can see which speech model does best on their Mac.

## What I checked, and what I didn't

Checked in the source at tag b13581: the transcription endpoint exists, works through the router mode we use, and accepts only the `json` format. Checked in this repository: everything in "How it fits the code".

Checked on an M4 Pro with macOS 26.6: `outrein listen --file` with two computer voices. All six lines were right, 24 seconds of speech took 1.1 seconds, and silence gave no invented words. The Mac also lists the programs using sound, Zoom and Chrome among them. macOS asks its microphone question while the device is being opened, and Core Audio doesn't return until somebody answers.

Telling voices apart, on the same Mac: in two half-minute recordings of real two-person talk, lines went to the right person, except a few words said over somebody else, which went to whoever had the floor. With four computer voices taking turns it mixed up two that sound alike. Half a minute of sound took it about a second.

Not checked: hearing a real app or a microphone, and real people talking. Both need somebody at the Mac to answer the permission questions, which is what [the test](listen/try-it.md) is for.
