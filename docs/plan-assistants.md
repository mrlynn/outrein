# Assistants: Pip's flock

Status: all three phases are built, except the blind taste test. The panel and menu bar pictures are mockups drawn over the app's own preview (`docs/assistants/mockups.mjs`).

## The short version

- **Assistants stand on the composer.** You see them on Home, click one, and it takes Pip's place. The sidebar gets no new rows.
- **No second app window.** The small ⌥Space panel becomes the assistants' window. It opens over any app, and you can pin it so it stays.
- **Pip is who you get when you don't pick anyone.** The others are birds too, each with a name, a job, a voice and limits.
- **Making one takes four answers** and a place to try it. Today it takes a form with a dozen settings.

![Home, with three assistants on the composer](assistants/home-light.webp)

## Why they feel unavailable today

Assistants already do a lot: instructions, up to three models, a tool allow-list, review and plan modes, and a check command. The trouble is reaching them.

| What happens now | Where |
| --- | --- |
| The picker is two levels down: Tools, then Assistant, then a menu | `App.tsx`, `ComposerSummary` |
| New Chat drops the assistant, so you pick it again each time | `newChat` clears `draftProfileId` |
| In ⌘K, "Use Wren" changes the chat you have open. It doesn't start one | `chooseProfile` |
| Replies are labelled with the model's name, never the assistant's | `MessageList.tsx` |
| Recents doesn't show who a chat was with | `Sidebar.tsx` |
| Quick Ask and the menu bar don't know assistants exist | `quickask.rs` |
| None come with the app, so the first thing you see is an empty form | `ProfilesDialog.tsx` |

## Does a separate window make sense?

Not a second full window. The window you'd want already exists, and it's Quick Ask.

| Option | For | Against |
| --- | --- | --- |
| A sidebar section | Always visible | Costs four rows with three assistants. In a full sidebar, Recents drops from about five visible chats to one or two, just after we made room for it |
| A separate assistants window | Room for everything | It needs its own list, chats, composer and settings. Chats live in two places, and you have to remember which window |
| **On the composer, and in the ⌥Space panel** | Where you already type, and in every app | Only a few fit, so the rest are in the name menu |

![A sidebar section pushes Recents off the bottom](assistants/option-sidebar-light.webp)

![A separate window repeats the main one](assistants/option-window-light.webp)

## The moments

### 1. Pick one

Click Wren and Wren steps up. The greeting and the hint in the box change to suit, and one line says what Wren can and can't do. Pip joins the row, one click away.

Up to four fit on the composer: the ones you used last. New Chat goes back to Pip.

![Wren has taken Pip's place](assistants/home-wren-light.webp)

### 2. In a chat

The assistant's name moves out of Tools and sits in the composer, where it's always visible. Replies carry the name, with the model beside it. Recents shows the bird, so you can find "the thing I did with Wren" at a glance.

Picking someone else hands over the same chat from your next message. Earlier replies keep the name of whoever wrote them.

![The name menu in a chat, and birds in Recents](assistants/chat-light.webp)

### 3. Over any app

⌥Space opens the panel with whoever you used there last. Tab moves to the next one. The pin keeps the panel open while you work in another app. ⌘↩ carries on in a full chat with the same assistant.

At first the panel only talks, as it does today: no files or web. An assistant that needs them says so and offers the full chat.

![The panel over another app](assistants/panel-light.webp)

The menu bar gets one row, below Listen to This Call.

![The menu bar](assistants/menu-light.webp)

### 4. Make one

Name, job, voice, limits. You talk to it on the right while you set it up. The fast and heavy models, the check command and plan mode move under More settings, and nothing is lost.

![Making Wren](assistants/make-light.webp)

## Personality on a small model

A long character description uses up a small model's attention. I'd keep it short: the tone words you pick and one or two lines it would really say, placed after the job. My guess is that examples steer small models better than adjectives. Before we rely on that, we should compare both on qwen3:8b and qwen4 in the Lab.

Personality never changes what an assistant is allowed to do. The switches set the tool allow-list, and that is enforced in code.

## The right model for the job

Each assistant is matched to a [job kit](kits.md), and your models are ranked by how they did on it. Wren uses Writing, Rook uses Engineering and Scout uses Knowledge work. For one you make, Outrein suggests a kit from what you say it's for.

| In the model menu | What it says |
| --- | --- |
| **Whichever I'm using** | The default. A model of its own means a wait while the Mac swaps models |
| **Tested on this Mac** | Jobs passed out of 12, speed and memory. Two models too close to call say so, by the kits' own rule |
| **Not tested yet** | Whether it fits in memory and can do what the assistant needs, such as use tools, with a Test button |
| **Nothing suitable** | The Model hub, showing models that fit |

Kits don't score voice. For that, a blind taste test: the assistant answers one of your prompts with two models, and you choose before the names are shown.

The list and the tests are built; [kits.md](kits.md#from-the-window) says how they run. It is a list in the sheet instead of a menu, so there is room for the results. The taste test is not built yet: until then, the try-out beside the list shows the voice.

## Who comes with the app

| | Job | Allowed at first |
| --- | --- | --- |
| **Wren** | Edits your writing and keeps your voice | Read files |
| **Rook** | Reads code and looks for what breaks | Read files |
| **Scout** | Looks things up and shows the source | Read files, go online |

You can change or delete any of them. Assistants you've already made stay, keep their emoji, and appear in the same places. The birds are poses we already have in `src/art/pip/scenes.png`, printed in a different ink. Each ink has its own dark-mode shade.

## Assistants, recipes and Listen

- **A recipe** is a job with steps and an end. **An assistant** is someone you go back to.
- **Listen** ([the plan](https://github.com/mrlynn/outrein/pull/51)) makes a meeting a chat, so the same name button works there: ask Wren to tidy the notes, for example. Pip does the listening. On Home, "Listen to a call" sits below the composer and the birds stand above it. Picking an assistant swaps that row for the line about limits; ⌘K and the menu bar still offer Listen.
- **Bots** (`docs/bots-design.md`) can later be an assistant with a schedule, so we don't need a second kind of helper. Schedules are built: see `docs/assistant-schedules.md`.

## How it fits the code

| Part | Change |
| --- | --- |
| `profiles` table | Migration v45 adds tagline, look and greeting. v47 adds the tone words and the example line. v48 adds the job kit |
| `messages` table | The assistant's id and name on each reply, so a handover keeps its history |
| `HomeView.tsx` | The row of birds beside Pip's spot |
| `Composer.tsx` | A name button and menu, replacing Tools › Assistant |
| `Sidebar.tsx`, `MessageList.tsx` | The bird and the name |
| `quickask.rs`, `QuickAsk.tsx` | An optional assistant in the request, its instructions after the panel's own, and the assistant kept when moving to a chat. The birds, Tab, the pin, and Ask an Assistant in the menu bar |
| `AssistantSheet.tsx`, `TryAssistant.tsx` | The new sheet, with the older fields under More settings, and the try-out. `Profile::prompt` puts the name, job and voice together |
| `kittest.rs`, `ModelChoice.tsx`, `ModelTestCard.tsx` | Tests a model on a kit from the window, reads the results back and ranks them |

## Phases

Each is one pull request and useful by itself.

1. **Within reach.** Birds on the composer, the name button, names on replies, birds in Recents, ⌘K starting a new chat, and the three starters.
2. **Make one.** The new sheet with Try it, voice and looks. Then, separately, the model menu with job kit results.
3. **Everywhere.** The ⌥Space panel with Tab and pin, and the menu bar row.

Each assistant now has a library of its own: [assistant-library.md](assistant-library.md).

Later, if you miss them: `@Scout` for a single reply inside someone else's chat, tools in the panel, and schedules.

## What I checked, and what I didn't

Checked in the code at `1c69d54`: every row in "Why they feel unavailable today". The preview confirms the layout fits at 1180 × 780.

Not checked: how well small models hold a voice, and how the panel behaves when pinned over a full-screen app.
