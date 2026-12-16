# Computer use

The agent can read another Mac app that is open on your screen, then press, type, scroll, pick menu items and open apps. It is off by default. This covers parts 1 to 4 of [the plan](plan-computer-use.md). The agent works from the accessibility tree first. If you allow it, a model that can read images can also see one app's window as a picture.

## Turning it on

1. Settings › Agent & Tools › Computer use › **Let the agent use other apps**.
2. **Open Privacy Settings** and switch on OpenHarness under Accessibility. macOS ties this to the app's signature. Builds are ad-hoc signed, so after each rebuild you may have to switch it off and on again.
3. For pictures: switch on **Let the agent see app windows**, then **Open Privacy Settings** and switch on OpenHarness under Screen & System Audio Recording. macOS may ask you to quit and reopen it.
4. Optionally allow an app in every chat (pick it from the open apps). Otherwise the agent asks the first time it wants an app in a chat: **Allow once**, **Allow for this chat**, **Always allow** or **Deny**.

## Tools

| Tool | Default | What it does |
|---|---|---|
| `ui_read(app, filter?, menus?)` | Allow | A numbered outline of the app's windows, such as `[e6] button "7"`. Refs stay the same across reads while the element stays put. Up to about 3,000 tokens. Use `filter` to narrow a long window. |
| `ui_click(ref)` | Ask | Presses the element (`AXPress`), or clicks its middle when it has no press action, and reports what changed, such as `[e1] text "0" → text "7"`. |
| `ui_type(text, ref?, replace?)` | Ask | Focuses the field and types (key events with Unicode text, sent to the app), or replaces its value. Never into password fields. |
| `ui_key(keys)` | Ask | `return`, `tab`, `down`, `cmd+s`, `cmd+shift+z`. App switching, Spotlight, Force Quit, lock screen and screenshot shortcuts are refused. |
| `ui_scroll(direction, amount?, ref?)` | Ask | Scrolls at the element or the window's middle. |
| `ui_menu(path)` | Ask | `File > Export…`, matched by title, ignoring "…". |
| `open_app(app)` | Ask | Opens an installed app by name or bundle id and waits for it. |
| `ui_screenshot(app?, marks?)` | Allow | A picture of the app's front window (never the whole screen), scaled so the long edge is at most 1,280 px, with the refs from the latest read drawn on it as pink boxes labelled `e12`. Offered only when pictures are on and the chat's model can see. |

| `click_at(point? \| x, y)` | Ask | Clicks a point in the window: a point from `locate` (`p1`), or x and y on the latest `ui_screenshot` in the chat model's own format (0–1000 for Qwen-family models, pixels for UI-TARS and Qwen2.5-VL). Points outside the window are refused. The result names the element it landed on. Offered with pictures or a pointer model. |
| `locate(description)` | Allow | Sends a fresh picture of the window, with no marks, to the **pointer model** and returns a point (`p1`) plus the ref under it, if any. The trace shows the picture with a ring where the model pointed. This works even when the chat's model can't see. |

With **Add a labelled picture to every read**, `ui_read` also attaches that picture. When pictures are on but that switch is off, a read that finds fewer than 3 named controls suggests `ui_screenshot`.

Pictures reach the model on a user message right after the tool result, because OpenAI-style APIs don't take images on tool messages. Only the latest 2 are kept in what the model is sent. Older ones become "(The screenshot taken here was removed to save room…)". You see every picture in the step trace. Windows are captured with macOS's `screencapture -l <window id>`, which uses ScreenCaptureKit under OpenHarness's own Screen Recording grant.

Settings › Computer use › **Ask before** decides when actions ask: every action (the default), only risky ones (typing, shortcuts with ⌘ or ⌃, Return, and presses or menu picks named like Send, Delete, Buy or Quit), or nothing once the app is allowed. A tool you set to Allow or Ask yourself in the tools table keeps that setting.

### Pointer models

Settings › Computer use › **Pointer model** picks a small vision model for `locate`, such as `qwen3-vl:4b` or Holo3.1 (`ahmadwaqar/holo-3.1` on Ollama). **Answers** says how it writes points: by model name (the default), 0–1000, pixels, or 0–1. `computer/grounding.rs` reads `(x, y)`, `[x, y]`, `x=…, y=…`, JSON, `<point>`, `click(start_box=…)` and boxes (their middle). It treats answers below 1 as fractions whatever the setting. Under **Ask before: risky**, a click on a point is risky unless it lands on a named element that doesn't sound risky.

### Which models can drive apps

The built-in probe suite (1.3.0) has two categories for this. Run them from Test, or in the Lab:

- **Can drive apps** (`computer_tree`, 4 probes, no vision needed): given an app's outline and a request, the model must call `ui_click` or `ui_type` with the right ref, such as Bold rather than Italic, or Send rather than Delete.
- **Can click** (`computer_point`, 4 probes, vision only): synthetic Mac windows bundled with the app (a Save dialog, an icon-only toolbar, a photo grid and a list of switches), each with a known target box. The answer is read through the model's coordinate adapter, so a model whose format we guess wrong fails here first. The new `point_in_box` expectation (`{"type": "point_in_box", "boxes": [[l, t, r, b]], "format": "auto"}`) also works in your own packs.

Settings › Computer use shows each model's latest **Can click** score and median time next to it in the Pointer model picker, names the best tested model, and offers to use it.

## Safety

- Password fields are listed without their value. A picture shows what the window shows, password dots included, so keep pictures off for apps with secrets on screen.
- These are never usable, whatever you allow: OpenHarness itself, System Settings, Keychain Access, Passwords, terminals (Terminal, iTerm, Ghostty, Warp, kitty, Alacritty, WezTerm), Script Editor, Automator, Shortcuts, Installer, and password managers. The list is `computer::NEVER`.
- Not offered to goals, project threads, subagents or headless runs.
- While a chat is using an app, the menu bar says so and has **Stop Using Apps**, and **Esc anywhere** stops the run.
- A click-through frame is drawn around the app's window with "OpenHarness is using Notes · Esc to stop" below it. You can turn it off in Settings.
- If you click inside that window, or type while the app is in front, the agent's next action is refused with "Paused". It then tells you where it stopped and asks whether to go on.
- The agent's own events carry a marker, so the watcher can tell them from yours. A mouse click puts the pointer back where it was.

## Testing on a Mac

The macOS tests drive the real Calculator and TextEdit. Run them from a terminal app that has Accessibility access (and Screen Recording for the picture test):

```sh
cd src-tauri
cargo test --lib computer::mac_e2e -- --ignored --nocapture
```

`calculator_adds_seven_and_two` presses 7 + 2 =. `textedit_types_and_reads_back` opens TextEdit, presses ⌘N, types a line and reads it back. `calculator_screenshot_has_marks` takes a labelled picture of Calculator.

The ui_ tools don't use the shell. A chat that tries `osascript` or System Events through `run_shell` is blocked by the Seatbelt sandbox on purpose. Turn computer use on instead.

Preview screens: `?preview=1#computer-ask`, `#computer-press`, `#computer-run`, `#computer-type`, `#computer-see`, `#computer-locate`, `#computer-use` (add `&trusted=1` for the granted state). The overlay on its own is `?overlay=1&app=Notes`.
