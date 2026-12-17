# Menu bar: Pip lives up there

Status: built. PR 1 (PR 124) and PR 2 (PR 126) merged; PR 3 adds the macOS 14 dressing (section headers, subtitles, badges, header Pip, Option-key Stop). The header uses the greeting row's image and subtitle rather than a custom view.

Today Outrein's menu bar item is a bracket glyph with a short menu (Quick Ask,
Open, New Chat, the chats that are working, Quit). This plan turns it into the
place you glance at to know what Outrein is up to, and act on it without
opening the window.

![Busy afternoon, light](menu-bar/busy-light.png)
![Busy afternoon, dark](menu-bar/busy-dark.png)

## What makes it lovable

1. **Pip is the icon, and Pip shows the state.** The bird you already meet on
   the home screen and in the reply line sits in the menu bar. It pecks while
   an agent works, raises a "!" when something needs you, hops once when a run
   finishes, and sleeps with a little "z" during Sleep & Dream. You learn the
   state from the corner of your eye, with no notification.
2. **Calm by default.** Pip moves only when something changed or is actively
   running. Idle Pip blinks once every 20 to 40 seconds and otherwise holds
   still. Reduce Motion turns every animation into a still pose.
3. **Answer without switching.** An approval can be allowed or denied from the
   menu. The Dream Journal, new models and Ratchet results are one click away
   the morning after.
4. **It knows the hour.** The header greets you the way the home screen does
   (Good morning / afternoon / evening, sometimes by name) and says what the
   model server is doing, in one line.
5. **It is a real Mac menu.** Native NSMenu, so it opens instantly, takes the
   system vibrancy and accent colour, works with the keyboard and VoiceOver,
   and looks right in light and dark without extra work.

## The icon

Pip is redrawn for the menu bar as 18 point **template** glyphs on an 18 point
grid, so one Pip pixel is exactly 2 px at 2x and 1 px at 1x. The pixels stay
crisp on every display and keep Pip's pixel-art look. Template images carry
only shape and alpha; macOS tints them black, white or the selection colour
itself, which is what native menu extras do. No colour in the bar.

The generator is `brand/pip/menubar.py` (Pillow, like `brand/pip/build.py`).
It writes `brand/pip/menubar/<frame>.png` at 2x plus a contact sheet. The build
copies them into the app (`include_bytes!`), so there is no runtime Python.

![States, light](menu-bar/states-light.png)
![States, dark](menu-bar/states-dark.png)

| State | When | Motion |
| --- | --- | --- |
| Idle | Nothing running | Blink every 20 to 40 s |
| Working | Any chat, Goal, subagent or Ratchet cycle is running | 4-frame peck, 6 fps |
| Needs you | An approval, plan or changeset review is waiting | Still, with a "!" |
| Done | A run finished while the window was not frontmost | One hop, then a dot until the menu is opened |
| Went wrong | A run failed while the window was not frontmost | Wince, held until the menu is opened |
| Asleep | Sleep or Dream is running | "z" drifts, 1 frame a second |
| Offline | The chosen model server does not answer | Dimmed to 35%, like a disabled menu extra |
| Using apps | Computer use is driving another app | Still, with a pointer |

When several apply, the first in this order wins: Using apps, Needs you, Went
wrong, Working, Asleep, Done, Offline, Idle. Using apps comes first because the
menu's first item is then the way to stop it.

Only Needs you, Asleep and Using apps change the icon's width (the "!", "z" and
pointer sit beside Pip). That shifts the neighbouring menu extras a few points
only when the state changes, never during an animation.

The tooltip and the accessibility label say the state in words, for example
"Outrein, working on 2 chats" or "Outrein, 1 approval waiting".

Settings › General › Menu bar keeps "Show in menu bar" and adds an **Icon**
choice: Pip (default), Pip without animation, or the classic brackets.

## The menu

![This morning, light](menu-bar/morning-light.png)

Sections appear only when they have something in them, in this order:

1. **Header.** Colour Pip at 32 pt in the pose of the moment, the greeting,
   and a status line: model, server and memory in use, or what Pip is doing
   ("Pip is using Safari"), or the night's summary in the morning ("Slept 6 h
   12 min · filed 16 facts"). A small dot shows the server: green ready, amber
   busy, grey offline.
2. **Stop Using Apps** (esc), first and alone, while computer use is active.
3. **Needs You.** Each waiting approval as "Run `cargo test`?" with the chat
   and project under it. Its submenu: Allow Once (↩), Always Allow in
   <project>, Deny (esc), Show in Chat. Plans and changeset reviews open the
   chat, because they need the full view. Up to 3, then "2 more…".
4. **This Morning.** After a night, until you review it or noon: Dream Journal
   (count to review), New Models (count, submenu of the releases with "Pull…"),
   Ratchet (candidates kept overnight). Each count clears as you look.
5. **Working.** Running chats with their current step ("Editing src/level.rs ·
   step 7 · 3 min"), Goal runs and Ratchet cycles. Click opens the chat; hold
   Option and the item becomes "Stop".
6. **Recent.** The last five finished chats from the past day, with a green
   check or amber warning and when. A blue dot marks one that finished while
   you were away and you have not opened yet. "Show All Chats…" opens the
   sidebar.
7. **Actions.** Quick Ask (with its shortcut), New Chat, Model ▸, Go to Sleep…
   (or Wake Pip while asleep).
8. **Footer.** Open Outrein, Settings…, Quit Outrein.

Holding Option while the menu is open also reveals "Copy Diagnostics" (app
version, server URL, loaded models) under Settings, the way the Wi-Fi menu
shows its details.

### Model submenu

![Model submenu, dark](menu-bar/models-dark.png)

A header with the server and its state, then the installed models with a check
on the default and "Loaded · 31.4 GB" under any that Ollama has in memory
(`/api/ps`). Choosing one makes it the default for new chats. **Unload All
Models** frees the memory in one click, which is the most useful thing a menu
bar item can do for a local-model app; it says how much it frees. Manage
Models… opens Settings.

### Using apps

![Using apps, light](menu-bar/computer-light.png)

## NSMenu, not a popover

A popover (a borderless webview window under the icon) could show richer rows,
but it loses on the things that make a menu bar item feel native:

* It opens late. A webview needs a first paint; an NSMenu appears on mouse
  down, every time.
* It handles focus and dismissal its own way. Menus track the mouse, close on
  any outside click or Esc, and do not take key focus from the app you are in.
* Keyboard and VoiceOver come for free with NSMenu, including type-to-select.
* Light, dark, accent colour, increased contrast and vibrancy are exactly
  right with NSMenu and only approximately right in CSS.

And NSMenu has grown enough to carry this design. Since macOS 14 it has section
headers, item badges ("4 to review"), and since 14.4 a subtitle line under an
item. Any item can also host a small custom view, which the header uses for
the colour Pip and the two lines of text, the way Apple's Wi-Fi and Bluetooth
menus do.

## How it is built

* **Menu items** are still built with Tauri's menu API (`MenuItem`,
  `Submenu`, `CheckMenuItem`), so ids and click handling stay where they are.
* **Decoration** goes through `objc2` on the NSMenu underneath: muda's
  `ContextMenu::ns_menu()` gives the NSMenu, and tray-icon's
  `ns_status_item()` gives the status item. A small `menubar/mac.rs` sets
  section headers, subtitles, badges, SF Symbols, Option alternates and the
  header view, keyed by item id. On macOS 13 (the app's minimum) the same rows
  fall back to a grey second line in an attributed title, a plain disabled
  header item, and the count in the title.
* **State hub.** A new `menubar.rs` owns a `TrayState`: running chats with
  their current step, pending approvals (already in `AppState.pending`), the
  sleep state (`sleep-state`), Dream Journal count (`night::pending_count`),
  new release count (`releases`), Ratchet review queue once it exists, Ollama
  `ps`, and `computer::driving_label`. Producers push changes into it; it
  rebuilds the menu at most every 250 ms and picks the icon state. The front
  end's `set_running_chats` keeps working and gains the step label.
* **Fresh when opened.** An NSMenuDelegate `menuWillOpen` refreshes relative
  times and polls Ollama `ps` (with a short timeout) so the numbers are current
  without polling all day. It also clears the Done and Went wrong marks.
* **Animation.** A Tokio task swaps the template frames with
  `set_icon_with_as_template` only while the state animates; idle blinks are
  scheduled one at a time. It checks
  `NSWorkspace.accessibilityDisplayShouldReduceMotion` and the Icon setting.
* **Approvals from the menu** call the same resolve path the chat's buttons
  use, so the chat updates as if you had clicked there.

## Build order

1. **PR 1: Pip in the menu bar.** Glyphs, the state hub, icon states and
   animation, tooltip and accessibility label, the Icon setting. Menu keeps
   today's items plus the header and Recent.
2. **PR 2: The full menu.** Needs You with actions, This Morning, Working with
   step labels, Model submenu with Unload All, Option items, macOS 14
   decorations and the macOS 13 fallback.

Each with screenshots from the real app on your Mac, light and dark.

## Open questions

1. Animation on by default (calm rules above), or Pip still until you turn it on?
2. Keep the classic brackets as an Icon choice, or drop them?
3. Greet by name in the menu header, or keep the name to the home screen?

## Mockups

Mockups are rendered from HTML by `node docs/menu-bar/mockups.mjs` (Inter
stands in for SF Pro), with the real glyphs from `brand/pip/menubar.py`. The
menu text and numbers are examples.
