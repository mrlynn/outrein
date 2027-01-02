# Outrein on your phone

Pip on your phone, connected to Outrein on your Mac over your own network. The plan is in [docs/plan-mobile-app.md](../docs/plan-mobile-app.md).

## Look at it in a browser

```sh
npm install
npm run mobile:dev     # http://localhost:1430, best in a phone-sized window
```

Add these to the address to jump to a state:

| Address | Shows |
| --- | --- |
| `?pair=0` | Perch, as if already paired |
| `?pair=0&ask=1` | A question from Pip |
| `?pair=0&chat=flaky` | A chat |
| `?pair=0&roost` | Roost |
| `?pair=0&mac=asleep` | The Mac asleep |
| `?pair=0&quiet=1` | Nothing going on |
| `&scheme=dark`, `&hour=21` | Dark, and the light at 9 pm |

In a browser it always shows a demo, since only the app can reach a Mac.

## Run it on an iPhone or in the simulator

You need Xcode, CocoaPods (`brew install cocoapods`), and Rust's iPhone targets: `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.

```sh
npm run mobile -- ios init    # once: makes the Xcode project, from src-tauri/ios/project.yml
npm run mobile -- ios dev     # asks which simulator or phone
```

Keep `ios dev` running while Xcode builds. If port 1430 is still taken after a failed try, `pkill -f mobile/vite.config.ts` frees it.

If `rustup` isn't found in your shell, it is in `~/.cargo/bin`. `npm run mobile` looks there by itself, and tells Xcode to.

After Xcode updates itself, simulators hang until you run `sudo xcodebuild -runFirstLaunch`.

If Tauri says a simulator SDK is not installed, your newest simulator is older than Xcode. `ios dev` then opens Xcode instead: leave it running, pick a simulator there and press Run.

## Connect it to your Mac

1. In Outrein on the Mac, open Settings, then Phone, and choose **Add a phone**.
2. On the phone, choose **Scan the code**. A simulator has no camera, so it asks for the link: choose **Copy as a link** on the Mac and paste it.
3. Compare the three words and choose **They match** on the Mac.

The two find each other by their keys, on the same network unless the Mac allows more (below). The phone keeps its key in the Keychain and tries the addresses the Mac last had. The Mac therefore always tries port 47310 first, and tells phones about it even when something else has it. macOS and iOS each ask once whether Outrein may use the local network.

## Away from home

**With Tailscale.** Turn it on on the Mac and on the phone, signed in to the same account. Settings, then Phone, shows what is still to do. Open Outrein on the phone once while the two share a Wi-Fi, or while both are on Tailscale: that is when it learns the Mac's Tailscale address. Pairing works over Tailscale too.

**With a relay.** In the same place, turn on **Reach this Mac without Tailscale**. Again, open Outrein on the phone once while it can reach the Mac, so it learns which relays to use. The Mac stays in touch with a relay, and the two use it to find each other. When a direct connection can be made they switch to it. Otherwise the relay passes on what they say, encrypted. It can't read that, but it sees which two devices talk, when, how much, and their internet addresses. Turned off, neither side contacts a relay.

The usual relays are [iroh's free ones](https://docs.iroh.computer/concepts/relays), meant for development and testing. **Change relay** names your own. `usual_relays` in `phone-link/src/relay.rs` is the one place that decides for everyone.

## Try it without your own chats

To try it without your own chats, run a Mac made for tests, with a scripted model behind it. It writes the link to a file, says yes by itself, and closes after five minutes:

Set `OUTREIN_PHONE_RELAY` as well to have it use a relay, such as `http://127.0.0.1:3340` for `iroh-relay --dev`.

```sh
OUTREIN_PHONE_LINK=/tmp/phone-link.txt cargo test --manifest-path src-tauri/Cargo.toml a_mac_for_a_real_phone -- --ignored --nocapture
```

Set `OUTREIN_PHONE_VOICE` to a folder with a copy of `voice` from Outrein’s data folder to hear the natural voice.

What a phone can ask for is all in `phone-link/src/proto.rs`. A phone can pick who answers in a chat, but never a cloud model. There is no message for "always allow", a setting or a folder, so a changed app can't ask for one either. Nor is there one to start Claude Code or Codex. It can say yes once or no to a command they ask about, by the id of that one question, which the Mac sends only while the person lets phones answer (`src-tauri/src/phone/roost.rs`).

## Dictate, and listen

The microphone in the chat box writes down what you say, and nothing is sent until you tap **Done** and send it, or tap the feather. The iPhone does this by itself (`requiresOnDeviceRecognition`), also when the Mac is away. It needs **Dictation** turned on in the iPhone’s settings, under General and Keyboard. Your voice can’t approve anything: that still takes a feather.

**Read aloud** is under each reply, and the speaker beside the microphone’s feather has the next answer read out as it is written. The Mac makes the sound with [Pip’s natural voice](../docs/read-aloud.md#a-natural-voice) when it has it. Otherwise, or in other languages, the iPhone’s own voice speaks. Choose one under the Mac’s name, **Pip’s voice**.

Neither works on Android yet, and a simulator may not write down speech.

## Where things are

| Path | What |
| --- | --- |
| `src/art/` | Feathers, the land seen through a tall window, Pip flying |
| `src/screens/` | Pair, Perch, a chat, and a question |
| `src/link/link.ts` | All the phone may ask of the Mac |
| `src/link/real.ts` | The Mac, as the app reaches it |
| `src/screens/RoostScreen.tsx` | Roost: every assistant’s work, sent only while it is on screen |
| `src/screens/WhoSheet.tsx` | Who answers: Pip or an assistant, and the model |
| `src/voice/` | Dictation (`ears.ts`) and reading aloud (`mouth.ts`). `core.ts` is what they ask of the phone |
| `src-tauri/src/voice/ios.rs` | The iPhone’s microphone, its own speech recognition, and its sound |
| `src/link/shelf.ts` | The latest chats, kept to read while the Mac is away |
| `src/link/demo.ts` | The stand-in for the Mac, for browsers and "Look around first" |
| `src-tauri/ios/Share/` | The share sheet other apps show. A program of its own, in Swift: it leaves what was shared in a folder, and `src-tauri/src/shared.rs` picks it up |
| `src-tauri/src/keeper.rs` | Calls the Mac, and calls again when it went away |
| `../phone-link/` | The messages and the encrypted link, shared with the Mac app |
| `src/useKeyboard.ts` | Keeps the page in place when the iPhone keyboard opens |
| `src-tauri/ios/` | The Xcode project’s template, and what Apple wants to know about data |
| `src-tauri/` | The shell. It is a package of its own, because the Mac app's can't be built for a phone |

Pip, the land, the theme and the colors come straight from the Mac app in `../src`, so a change there shows up here too. `npm run check -- mobile` checks types and the build. CI doesn't build the shell yet.
