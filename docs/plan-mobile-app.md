# Outrein on your phone

Status, 26 December 2026: phase 0 is done, and phase 1 works at home: pairing, Perch, chats, yes and no, plans, Face ID or the passcode before a yes, stopping, and notes that wait for the Mac. The phone app is in [`mobile/`](../mobile/README.md), the Mac's side in `src-tauri/src/phone/`, and what they share in `phone-link/`.

Since then: file changes on the phone, reaching the Mac over Tailscale, a Mac that stays awake while the phone needs it, and recent chats that open without the Mac. The phone picks who answers, Pip or an assistant, and the model behind it. It is never offered a cloud model, nor an assistant that brings one, and the Mac turns them down if asked. A new chat for which nobody picked uses the model picked on the Mac, or the last local one if that is in the cloud.

Decided by Michael on 27 December 2026: the iPhone app is finished and made ready for release before the private relay (step 2 below). It goes to TestFlight first, then the App Store. The icon, the privacy page and Apple's privacy manifest are in, and so is sharing links and text to Pip. Still to come: sharing photos and files, store pictures and texts, and the steps in Michael's Apple account. Outside testers also need a published Mac release that has the phone connection in it.

Decided by Michael: companion first, and it must be beautiful, with Pip, etched art and feathers. He tests on an iPhone; Android is tested in an emulator.

## The short version

- **Build a companion first.** The phone reaches Outrein on your own Mac, where your models, files and tools already are. You chat with Pip, see what is running, and answer when Pip needs a yes or no.
- **Add a small model on the phone second.** It covers the times your Mac is off or out of reach. It chats and takes notes, and it doesn't pretend to be the full agent.
- **One app for iPhone and Android,** made with Tauri 2, React and MUI like the Mac app. Before we commit, a short trial has to show that typing feels right on an iPhone.
- **The first version uses no server of ours.** It works on your home Wi-Fi, and elsewhere if you run Tailscale. Reaching the Mac from anywhere without Tailscale needs a relay, and notifications need a small service. The steps are below.

## Why a companion first

| | Companion to your Mac | Model on the phone | Both at once |
| --- | --- | --- | --- |
| What Pip can do | Everything Pip does on the Mac | Chat, summaries, notes | Everything |
| Model size | Whatever your Mac runs | About 2 to 4 billion parameters | Either |
| Works with the Mac off | No | Yes | Yes |
| New code | A connection and a phone interface | An engine on two systems, downloads, heat and memory limits | All of it before anything ships |

The agent is what makes Outrein different, and an agent needs files, a shell and apps to act on. A phone gives an app very little of that.

Phone models are useful but limited. In [one set of tests on an iPhone Air](https://ananasdda.github.io/pocket-ai-lab/benchmarks/), Qwen3.5 2B wrote 37 tokens a second. Qwen3.5 4B, our starter model, wrote 15 and slowed by 31% as the phone got hot. I found no comparable measurements for Android phones, so we would have to make our own.

LM Studio already does part of this. Its iPhone app, Locally, [reaches models on your Mac](https://lmstudio.ai/docs/lmlink/lmlink-in-locally) over an encrypted link, and both ends sign in to an LM Studio account. Its page doesn't mention tools, approvals or Android. Coding agents have phone apps too, and [several can answer approvals](https://openagents.org/use-cases/phone-apps-for-coding-agents). Our place is between them: a whole agent on your own models, with no account.

## What it is like to use

**Pairing.** On the Mac, choose **Add a phone** and a code appears. Point the phone at it. Both show the same short word, you confirm on the Mac, and Pip flies from one screen to the other. There is no sign-up.

**Perch, the first screen.** Pip sits at the top, in the mood that fits what the Mac is doing. Below are three things, in this order:

1. **Needs you.** Approvals, plans and file changes that are waiting.
2. **Running now.** The same list the Mac keeps, each with Stop.
3. **Recent chats.**

**Chat.** The same conversation as on the Mac, live on both. Tool steps fold into one line that opens when tapped. You can pick an assistant and a model.

**Send to Pip.** Share a photo, link or file from any app. If the Mac is asleep, the phone keeps the message, says it is waiting, and sends it once the Mac is back.

**Learning.** Pip explains where each answer was made: "Your Mac wrote this with Qwen3.5 9B. Nothing left your network." If the chat uses a cloud model, it says that instead.

### How it looks

The phone uses the Mac app's own art and code, not copies: the engraved land, Pip, the inks and the type.

![Perch, a question from Pip, and a chat](mobile/screens.webp)

Feathers are the phone's own idea, and each one does a job:

- **Saying yes.** Hold the feather and ink runs from the quill to the tip in about a second. Let go early and it drains away. A slip of the thumb can't approve a command.
- **How far along.** A job that can be counted is a partly inked feather. One that can't is a whole feather that stirs.
- **What Pip did.** Each step in a chat is one more barb on a shaft.
- **Sending.** The send button is a feather, and it drifts off with your message.

Every feather is engraved in code, stroke by stroke, and barred like a wren's (`mobile/src/art/plume.ts`).

### What the first version leaves out

Settings, model downloads, the Lab, Ratchet, recipes, editing files, and iPad or tablet layouts. The Mac remains the place for those.

## What a phone may do

A phone gets lost more easily than a Mac, and approving on a small screen invites haste. So:

| Allowed from the phone | Only on the Mac |
| --- | --- |
| See Roost, move its cards between Ideas and Ready, allow or deny a command of Claude Code or Codex once, and start or stop them on a card, if you turn that on | Say what Claude Code or Codex is told, or let them always do something |
| Send messages, stop work | Change permissions, rules or folders |
| **Allow once** and **Deny** | **Always allow**, for a tool, folder or app |
| Approve or reject a plan | Add servers, keys, plugins or connected apps |
| Apply or turn down file changes, file by file, after opening them | Pair another phone |

"Always allow" for terminal commands on the Mac doesn't cover the phone: a command asked for from the phone needs a yes each time. A saved rule for that very command still lets it through.

- An approval shows the entire command, never a shortened one. Allowing asks for Face ID, a fingerprint or the phone's passcode.
- The Mac enforces this table. A modified phone app gains nothing.
- Each phone has its own key. **Remove phone** on the Mac cuts it off at once.
- Phone access is off until you turn it on.
- The phone keeps recent chats so they open quickly. They are encrypted, and you can turn this off.

## How it works

```
 Phone                                    Your Mac
 React + MUI screens                      Outrein
 small Rust core     <-- encrypted -->    bridge -> runtime.rs -> agent
 key in Keychain/Keystore                 allow-list, paired phones
```

**Mac side: a new `bridge` module.** Much of the groundwork exists. `runtime.rs` was written to serve several clients without depending on Tauri, and the terminal interface already uses it for messages, stopping and approvals. The new parts are:

- **Sharing a run between screens.** Today a run reports only to the window that started it. Its events need to go to everyone watching, with numbers so that a phone that drops off can catch up.
- **A short list of requests** for the phone, about 15. The Mac app has 488 commands, and none of them is reachable unless we put it on the list.
- **Paired phones,** with their keys and a log of what each one approved.
- **Staying awake.** A sleeping Mac can't answer. The phone says so plainly. The Mac stays awake while a phone is connected, for ten minutes after, and until a reply the phone asked for is done. A switch keeps it awake whenever it is plugged in. A closed laptop still sleeps (`src-tauri/src/awake.rs`).
- **Chats to read without the Mac.** The phone keeps the latest twelve in its cache folder, which isn't backed up, and deletes them when the Mac is forgotten or removes the phone (`mobile/src/link/shelf.ts`).

**Shared code.** Message types and the connection go into a small Rust crate that both apps use. The Mac app's own crate can't move to a phone: 33 of its files start other programs, which iPhones don't allow.

**Connection.** I recommend [iroh](https://docs.iroh.computer/concepts/relays), a Rust library that connects two devices by their keys and encrypts everything between them. It [reached 1.0 in June](https://pinggy.io/blog/iroh_1_0_dial_keys_not_ips/). On the same network the devices talk directly. The same code later reaches the Mac from anywhere, so nothing has to be rewritten.

### Choosing the app framework

| | For | Against |
| --- | --- | --- |
| **Tauri 2 (recommended)** | Same React, MUI, theme, Pip art and Rust as today | Runs in a web view, and [an iPhone keyboard bug that pushes the page off screen](https://github.com/tauri-apps/tauri/issues/9907) is still open |
| Expo / React Native | Native scrolling and keyboard | MUI doesn't run there, so every screen, the theme and Pip are rebuilt |
| Swift and Kotlin | Best feel on each phone | Two apps to write and keep in step |

The keyboard bug matters because this is a chat app. It is the first thing to test, on a real iPhone. If we can't make typing feel right, we switch to Expo. The Mac bridge and the Rust crate stay as they are.

**Tried on 26 December 2026** in the iPhone 17 simulator (iOS 27.0): the page stays in place, the box sits just above the keyboard and grows with the text, and long chats scroll with the keyboard open. So we stay with Tauri, unless a real iPhone shows something the simulator can't.

## Phases

Each one is useful by itself and ends with a test you can do.

**0. Trial.** One chat screen on a real iPhone and a real Android phone, connected to the Mac.
*Done when:* the keyboard behaves, long replies scroll smoothly, Pip moves without stutter, and the connection recovers after the phone has been locked. This decides Tauri or Expo.

**1. Companion at home.** The bridge, pairing, Perch, chat, approvals, sharing to Pip, and removing a phone. Installed through TestFlight on iPhone and directly on Android.
*Done when:* you start a job on the Mac, walk to the kitchen, approve a command and read the result, without touching the Mac.

**2. Away from home.** A connection from anywhere, and notifications when Pip needs you. It has three steps of its own, below.
*Done when:* the same test passes on mobile data, with the app closed when Pip asks.

**3. Pip in your pocket.** A small model on the phone, using llama.cpp as the Mac's built-in engine does. Pip offers to pass a job to the Mac when it returns. A model has to pass our starter tests on phones before we offer it.
*Done when:* airplane mode still gives you a useful chat.

**4. In the stores.** App Store and Google Play.

The store release comes after phase 3 for a reason. Apple says an app should [work on its own without another app installed](https://developer.apple.com/app-store/review/guidelines/) (rule 4.2.3). LM Studio's app reached the store with a Mac link, but it also runs models itself. A companion with nothing to do on its own could be refused.

Google asks [newer personal accounts for 12 testers over 14 days](https://goingstellar.ro/research/google-play-developer-account-2026-personal-vs-organization/) before a release, and shows your legal name on the listing.

## Reaching the Mac from anywhere, in three steps

Michael decided on 27 December 2026 to do this in steps: Tailscale first, then a private relay of our own, then relays for everyone. Only the first has a go-ahead to build.

### Step 1: Tailscale made easy

Tailscale puts someone's own devices on one private network, wherever they are. Its [Personal plan](https://tailscale.com/pricing?plan=personal) is free for up to 6 people, for non-commercial use.

- The Mac tells the phone its Tailscale address. Before this, it left that address out, so the phone could **not** reach it over Tailscale.
- Settings shows what is still to do: Tailscale on the Mac, Tailscale on the phone, and opening Outrein once at home.
- An iPhone can [turn Tailscale on by itself](https://tailscale.com/docs/features/client/ios-vpn-on-demand?tab=ios) on mobile data.

*It costs us nothing, and we see nothing.* Tailscale is a company with an account system of its own, and people have to install a second app.

*Done when:* the phone reaches the Mac on mobile data with Wi-Fi off.

### Step 2: a private relay

A relay is a meeting point on the internet. The phone and the Mac use it to find each other. iroh says [about 9 in 10 connections](https://docs.iroh.computer/about/faq) then go direct, and the relay carries the rest, encrypted.

The connection is built, as a switch that is off. It uses iroh's free relays, or one you name. The free ones are [for development and testing](https://docs.iroh.computer/concepts/relays), so this step picks one to rely on, for Michael and a few testers.

| | Costs | Includes |
| --- | --- | --- |
| [Shared, rented from iroh](https://docs.iroh.computer/iroh-services/relays/shared) | $19 a month | 100 GB of relayed traffic, then $0.09 a GB. 10,000 connections at once. 5 MB a second. Four relays around the world |
| [Dedicated, rented from iroh](https://docs.iroh.computer/iroh-services/relays/managed) | $199 a month for each region, on top of the $19 plan | 250 GB, then $0.09 a GB. 60,000 connections at once |
| Our own server | A small server, a domain and our time | What the server can carry. The relay is open source and can be limited to a list of devices, or to those with a password |

A rented relay asks for a key, and the app can't send one yet. That is the work in this step.

*Done when:* a few testers use it for two weeks without Tailscale.

### Step 3: relays for everyone

**Would the $19 relay carry a community?** By traffic, yes. This is our estimate, not a measurement: a busy person moves about 200 MB a month, because a reply is sent again as it grows. 100 GB then carries about 500 people whose connection never goes direct. If that is 1 in 10, that is about 5,000 people. Phones on mobile data may go direct less often than average, so step 2 should measure it. Each Mac also holds a connection all day, so 10,000 Macs is the other limit.

**The key is the harder problem.** The rented relay's key [belongs to the whole project](https://docs.iroh.computer/concepts/relays), and anyone who has it can use the relay on our account. Outrein is open source, so the key can't ship inside it. There are three ways around that:

1. **A small service of ours** that holds the key and gives each Mac its own pass. It can also refuse someone who abuses it.
2. **Our own relay that asks such a service** whether to let a device in. The open source relay supports that.
3. **A relay anyone may use,** with a speed limit for each device. It is the least work, and it invites abuse by strangers.

I'd choose the first. It is also the place that could send notifications later.

**Scaling.** Relays keep nothing, so more people means more relays, nearer to them. The list lives in one place in the code. iroh recommends [at least two regions](https://docs.iroh.computer/deployment/dedicated-infrastructure), so one going down doesn't cut everyone off.

*Done when:* someone we don't know turns it on and it works, and we can see its cost per person.

### What a relay's operator can see

| | Can the operator see it? |
| --- | --- |
| Chats, files, commands and answers | No. Only the phone and the Mac hold the keys |
| [Which two devices talk, when and how much](https://docs.iroh.computer/concepts/security-privacy) | Yes, while the relay carries it |
| Their internet addresses, and so roughly where they are | Yes |
| Names, email addresses, accounts | No. Outrein has none |

With iroh's relays that operator is iroh. With our own, it is us, and from step 3 on it is about other people. Before then we need:

- A short privacy page that says exactly the above.
- No logs of who talked to whom, and a stated time after which everything else is deleted.
- The switch off by default, and Tailscale or a relay of your own as equal choices.

In short: "We can't read what you say. We only help your two devices meet, and you can use your own relay instead."

### Notifications

A closed app gets alerts only through Apple and Google, and they accept them only from a sender holding our app's key. That key can't ship inside an open source app, so this also needs a small service. The alert would say only "Pip needs you", and the phone would fetch the rest from the Mac. Apple or Google learns that an alert was sent, and when. This is not decided, and it fits best with step 3.

## Risks

| Risk | What we do |
| --- | --- |
| Typing feels wrong in the web view | Test it first, with Expo as the way out |
| iPhones cut connections when an app closes | Numbered events, so the phone catches up on return. Notifications in phase 2 |
| Someone approves without reading | Full command, Face ID, allow once only |
| The Mac app grows a door to the network | Off by default, paired keys only, a short list of requests, and a security review before phase 1 ships |
| Two apps fall out of step | A version number in the first message. An older phone keeps the parts that still work |
| Phone work slows the Mac app | The bridge is separate, and phase 3 waits until the companion is in daily use |

## What I haven't checked

- Nothing here has run on a phone. The Tauri and iroh choices rest on their documentation and on other people's reports.
- The phone over Tailscale or a relay on real mobile data. Both are built and tested on computers.
- Speeds on Android phones, and on iPhones other than the Air.
- Whether you have a Google Play account.
