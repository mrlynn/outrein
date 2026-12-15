# Plan: computer use

Let the agent see and operate other Mac apps, the way it already reads files and runs commands. A person says "add these three numbers in Numbers" or "file this PDF in Finder", and the agent looks at the app, clicks, types and checks what happened, with the person watching and able to stop it at any moment.

This plan covers four pieces (eyes, hands, a model that can point, and safety), how they fit the agent loop and permission system we already have, which open-weight models can drive it today, and a build order that starts with a small first PR: read an app's accessibility tree and click a button in one allowed app.

Nothing here is built yet. As with earlier plans, merging this doc is the go-ahead for PR 1.

## 1. The idea in one line

Text first, pixels when needed. macOS already describes every native window as a tree of buttons, fields and menus with names. A 9B local model is far better at reading "button 'Save' [e14]" and answering `ui_click e14` than at finding the Save button in a 2560×1600 screenshot. So the agent reads the accessibility tree by default, acts on elements by reference, and only falls back to screenshots and a pointing model when an app has no useful tree (games, canvases, some Electron apps).

That ordering is the main difference from cloud computer-use products, which lean on large frontier vision models. It is what makes computer use realistic on a laptop with Ollama.

## 2. What we have to build on

Most of the harness is already there:

| Need | Already in OpenHarness |
|---|---|
| A loop that calls tools and feeds results back | `agent.rs` (`run_one`, `execute_call`), with step limits and repeat detection (`steplimit.rs`) |
| Per-tool Allow / Ask / Deny, approval cards, "always allow" | `tools::Permission`, `agent::Decision`, Settings › Agent & Tools |
| A pattern for scoped grants ("allow this folder for this chat / always") | `folders.rs` and the folder card, which is the model for the app grant card below |
| Hooks and command rules, strictest wins | `hooks.rs`, `rules.rs` |
| Images in and out of tool results | `vision.rs` (per-model vision detection), `AppState.tool_images` side channel |
| Model probes and a Lab to compare models | `probes.rs`, `src-tauri/probes/suite.json` (has a `vision` category), Lab views |
| A menu-bar presence and global shortcuts | `quickask.rs` (tray icon, `tauri-plugin-global-shortcut`) |
| Benchmarks of real tasks | `bench/` |

Michael's Mac today (checked 2026-12-15): macOS 26.6, 48 GB, Ollama 0.40.22. Both `qwen4` and `qwen3.5:9b` report the `vision` and `tools` capabilities, so the screenshot path can be tried with models already installed.

## 3. Eyes

### 3.1 The accessibility tree (default)

New module `src-tauri/src/computer/ax.rs` reads an app's windows through the AX API (`AXUIElementCreateApplication`, then children, role, title, description, value, enabled, focused, frame). It produces a compact numbered outline that fits in a small context:

```
Calculator — window "Calculator" (focused)
  [e1] button "Clear"
  [e2] button "7"   [e3] button "8"   [e4] button "9"   [e5] button "Divide"
  ...
  [e18] text "0"  (display)
```

Rules for the outline:

- Only visible, on-screen elements in the frontmost window of the named app, plus its menu bar on request (`include: "menus"`).
- Skip layout-only groups with no name and one child; collapse long lists to the first 40 rows with a "… 312 more, ask with `filter`" line.
- A `filter` argument ("save", "row containing invoice") narrows a large tree before it reaches the model.
- Refs (`e14`) are stable for one read. Each read gets a generation number, and acting on a ref from an older read re-resolves it by role + title + path, or fails with "the window changed, read it again".
- A hard budget (default 3,000 tokens per read, scaled by `budget.rs` to the model's window).
- Secure text fields (`AXSecureTextField`) are listed as `password field` with no value, always.

Crate choice is part of PR 1. Candidates on docs.rs: `axuielement` (0.9, thin AX bindings), `xa11y` (cross-platform tree reader aimed at agents), or direct `objc2-application-services` bindings. Preference: the thinnest binding we can test, behind our own trait so the rest of the code never sees AX types.

### 3.2 Screenshots (when the tree is not enough)

`computer/capture.rs` captures one window (not the whole screen) through ScreenCaptureKit (`SCScreenshotManager`), downscaled so the long edge is at most 1,280 px (configurable). Window capture keeps other apps, notifications and the person's other work out of the image.

Screenshots go to the model only when the chat's model has vision (`vision::detect`). Today tool images are deliberately kept off the model wire (they are for the person). Computer use needs the opposite, so:

- A computer-use screenshot is sent to the model as an image on the tool result (or, for backends that ignore images on tool messages, as a follow-up user message holding only the image). PR 3 checks which works on Ollama, LM Studio and MLX.
- Only the latest 2 screenshots stay in the wire history. Older ones are replaced by "(screenshot taken at step 7, removed)", which `vision::strip_images` already knows how to write. Without this, a 20-step run fills a 32k window with images.
- The person sees every screenshot in the step trace, as with image tools today.

### 3.3 Combining them

`ui_read` returns the tree. When the tree is empty or thin (fewer than 3 named elements), the result says so and suggests `screenshot`. When the model has vision and the person turns on "Show screenshots with the tree", `ui_read` attaches a screenshot with small ref labels drawn on each element (set-of-marks), so a vision model can map what it sees to refs without producing coordinates at all. Drawing labels uses the `image` + `imageproc` crates we already ship.

## 4. Hands

`computer/input.rs`, all behind one trait so tests run on Linux with a fake desktop.

| Tool | What it does | How |
|---|---|---|
| `ui_read(app, filter?, include?)` | Returns the outline above | AX |
| `ui_click(ref)` | Presses an element | `AXPress` first. If the element has no press action, a CGEvent left click at the centre of its frame |
| `ui_type(text, ref?)` | Types into the focused or named field | `AXValue` set for plain fields when possible, else CGEvent key events with Unicode strings |
| `ui_key(combo)` | Presses a key or shortcut (`cmd+s`, `return`, `tab`) | CGEvent with flags |
| `ui_scroll(ref?, direction, amount)` | Scrolls | CGEvent scroll wheel |
| `ui_menu(app, path)` | Picks a menu item (`File › Export…`) | AX menu bar, `AXPress` |
| `open_app(name)` | Launches or focuses an allowed app | `NSWorkspace` / `open -b` |
| `screenshot(app)` | One window image | ScreenCaptureKit |
| `click_at(x, y)` | Clicks a point in the last screenshot | CGEvent, with the point mapped from screenshot pixels to screen points |

Every event the app posts carries a marker in `kCGEventSourceUserData`, so the kill switch (§6.4) can tell the agent's input from the person's.

After any action the tool waits for the UI to settle (AX notifications or a short 150–400 ms poll, capped at 2 s) and returns a short diff: "window title changed to 'Untitled 2'", "[e18] text '0' → '9'". Small models do much better when the result says what changed instead of asking them to re-read everything.

These are ordinary tools in `tools::specs()` style, offered only when computer use is on, listed under a new "Computer" group in Settings › Agent & Tools, and checked through the same order as everything else: assistant profile → pre-tool hooks → command rules → tool setting → app grant (§6.2). Strictest wins.

## 5. A model that can point

Tree-first means most steps need no coordinates. For the steps that do, there are two choices, and the Lab decides between them per model.

### 5.1 What runs locally today (checked December 2026)

| Model | Sizes | Licence | Local runtime | Notes |
|---|---|---|---|---|
| **Qwen 3.5 / qwen4** (what Michael has) | 9B, 35B-class | check per model | Ollama (installed) | Vision + tools in Ollama. The Qwen-VL line is trained on GUI grounding and agent tasks. First thing to measure, since there is nothing to download. |
| **Qwen3-VL** | 2B, 4B, 8B, 30B, 32B | Apache 2.0 | Ollama library (`qwen3-vl:8b` is 6.1 GB) | Ollama's page describes GUI operation and 2D grounding with relative coordinates. |
| **Holo3.1** (H Company, June 2026) | 0.8B, 4B, 9B, 35B-A3B | Apache 2.0 | GGUF quantizations for llama.cpp / Ollama / LM Studio; community Ollama tag `ahmadwaqar/holo-3.1` | Built on Qwen 3.5 for computer use, with function calling. Strong candidate for a small dedicated pointer. |
| **UI-TARS-1.5-7B** (ByteDance) | 7B | Apache 2.0 | Community GGUF; not in the Ollama library | Older (2025), Qwen2.5-VL based, uses its own action text format and absolute pixels on a resized image. Worth one row in the comparison, not a default. |
| **Fara1.5** (Microsoft, May 2026) | 4B, 9B, 27B | open weights | Community GGUF | Browser-only agent. Not a fit for desktop apps; note it for a future web tool. |

The coordinator's earlier note named UI-TARS and Qwen-VL from memory. Both still exist, but the newer Qwen 3.5–based models (Holo3.1, and Qwen itself) are the better starting point in December 2026. Model availability changes fast, so the Lab probe below is the source of truth, not this table.

### 5.2 Main model or a separate pointer

- **One model.** If the chat's own model passes the "can click" probe, it handles screenshots and `click_at` itself.
- **Main model + pointer.** If it does not (or has no vision), the main model keeps planning in text and calls `locate(description)` ("the blue Export button at the bottom right"). A small pointer model (for example a 4B grounding model) receives the screenshot and the description and returns a point. This mirrors the image review model setting from `imagereview.rs`.

A per-model adapter (`computer/grounding.rs`) turns each model's output into screen points: absolute pixels on the sent image, relative 0–1000, or 0–1, with the model's own resize rules. The adapter for each family is chosen by name and confirmed by the probe, which catches a wrong guess immediately (every click lands in the wrong place).

### 5.3 Model Lab: the "can click" probe pack

A new probe pack `src-tauri/probes/computer.json`, category `computer_use`:

- **Tree probes (no vision needed).** Given an outline and a goal ("turn on Bold"), the model must call `ui_click` with the right ref. Scored by the existing `ToolCall` expectation. These tell us which text models can drive apps at all.
- **Point probes (vision).** Given a screenshot of a synthetic Mac-like window (rendered from fixture HTML, like our screenshot harness, so we own them and know every box) and "click Save", the model must answer a point. New expectation type `PointInBox { boxes, format }`, scored as a hit if the adapted point lands inside the target box.
- **Results** show in the Lab as a "Can click" column: tree accuracy, point accuracy, median latency. Settings uses it to recommend a pointer model, the way the Welcome screen recommends a chat model by RAM.

`bench/` gets a few end-to-end desktop tasks for PR 4 (Calculator arithmetic, TextEdit write-and-save, Finder rename), run on Michael's Mac only, since they need a real desktop.

## 6. Permissions and safety

Computer use acts with the person's own access to everything on screen, so it starts off, stays visible, and is easy to stop.

### 6.1 macOS permissions (TCC)

- **Accessibility** is needed to read the tree and post input (PR 1). Check with `AXIsProcessTrusted`; if missing, Settings shows a card with "Open Privacy & Security" (deep link to the Accessibility pane) and a "Check again" button. We never prompt at launch, only when the person turns computer use on.
- **Screen Recording** is needed for screenshots (PR 3). Check with `CGPreflightScreenCaptureAccess`, request with `CGRequestScreenCaptureAccess`, same card pattern. macOS may re-confirm this grant periodically, so the card must also handle "was granted, now isn't" mid-run by pausing and saying so.
- **Signing matters.** Releases are ad-hoc signed today (`signingIdentity: "-"`). macOS ties these grants to the app's designated requirement, which ad-hoc code does not have, so every new build looks like a new app and both grants are lost after each update. Apple's forum answer is to sign with a stable identity (an Apple Development certificate is enough for Michael's own builds; Developer ID for wider sharing). During `tauri dev`, the grant goes to the terminal app that launched it. See open question 1.

### 6.2 App allow-list and grants

Setting `computer_use` (JSON, no migration):

```json
{ "enabled": false, "apps": ["com.apple.calculator"], "approve": "each", "screenshots": false,
  "pointer": null, "maxActions": 60 }
```

- Computer tools act only on apps in the list, by bundle id. Asking for another app shows an **app card**, modelled on the folder card: Allow once · Allow in this chat · Always allow · Deny.
- **Never allowed**, whatever the setting: OpenHarness itself, System Settings, Keychain Access, Passwords, Terminal/iTerm/Ghostty and other shells (they would bypass the command sandbox and rules), Installer, and any app with a password manager bundle id. The list lives in code with a test, like `folders.rs`'s never-grantable paths.
- `approve: "each"` (default) asks before every acting tool (`ui_click`, `ui_type`, `ui_key`, `click_at`…); reads never ask once the app is granted. `"risky"` asks only for typing, keys with ⌘, and clicks on elements whose title matches send/buy/pay/delete/submit/confirm/sign. `"none"` is available but labelled clearly.
- The approval card shows the target app, the element ("button 'Delete'") and, when screenshots are on, a crop around the click point.
- Typing never goes into a secure field. Clipboard is not read in v1.
- Headless runs, Goal mode, threads in the queue and subagents get no computer tools in v1. They have nobody watching.
- `maxActions` caps acting steps per turn (separate from `max_tool_steps`), with the same Continue button.

### 6.3 "Agent is driving" overlay

While a computer tool is running:

- A transparent, click-through, always-on-top Tauri window draws a thin accent border around the target window and a small pill: "OpenHarness is using Calculator · Esc to stop". A brief ripple marks each click so the person can follow along.
- The menu-bar icon (from Quick Ask) switches to a driving state with a Stop item.
- The chat's step trace shows each action with its before/after diff.

PR 1 ships the menu-bar state and in-chat banner only; the screen overlay comes with typing in PR 2, when the agent first moves things the person would not expect.

### 6.4 Kill switch

- **Esc** stops the run: a session event tap (allowed once Accessibility is granted) watches for Esc key-downs that do not carry our marker, cancels the turn through the existing stop path, and releases any held keys or mouse buttons.
- **Person takes over:** any mouse movement or key press without our marker pauses computer use for that turn and posts "Paused: you used the mouse. Continue?" This stops the agent and person fighting over the cursor.
- The tray Stop item and ⌘. in the chat do the same.

### 6.5 Record

Each action is already a trace step (kind `computer`), so transcripts and exports include what was clicked and typed. Typed text into fields the person marks sensitive is shown as `•••` in the trace.

## 7. Build order

One PR at a time, each merged before the next starts.

**PR 1: read the tree and click, in one allowed app** (the small first PR)

- `computer/` module: `Desktop` trait, macOS AX implementation, fake implementation for tests.
- Tools `ui_read(app, filter?)` and `ui_click(ref)` (AXPress only, no synthetic mouse events yet). The app must already be running.
- `computer_use` setting with `enabled` (off) and `apps`; never-allowed list; app card (Allow once / this chat / always / deny); `ui_click` defaults to Ask.
- Accessibility permission check and Settings card under Agent & Tools › Computer.
- Esc kill switch and tray "driving" state.
- Trace step kind `computer` with the after-click diff.
- Off for headless, Goal, threads, subagents.
- Tests: outline building, ref re-resolution, never-allowed list, permission order, all on the fake desktop on Linux. A macOS-only test that opens Calculator, reads the tree and presses `7`, `+`, `2`, `=` and checks the display says `9`, run on Michael's Mac.
- Preview route `?preview=1#computer-use` for screenshots of the card and settings.
- Demo: in a chat with `qwen4`, "What's 7 + 2 in Calculator?" The agent reads Calculator, clicks four buttons with approval, reads the answer.
- No migration.

**PR 2: hands.** `ui_type`, `ui_key`, `ui_scroll`, `ui_menu`, `open_app`; CGEvent click fallback; settle-and-diff; screen overlay; person-takes-over pause; secure field guard; `approve: "risky"` mode.

**PR 3: eyes.** ScreenCaptureKit window capture, Screen Recording permission card, screenshots on the model wire with the keep-latest-2 rule, set-of-marks labels on `ui_read`.

**PR 4: pointing.** `click_at` and `locate`; pointer model setting; per-family coordinate adapters; `computer.json` probe pack with `PointInBox`; Lab "Can click" column; desktop bench tasks.

**Later, if wanted:** computer use in Goal mode and threads with a stricter policy; browser control through the Chrome DevTools protocol for Chromium and Electron apps (their AX trees are often thin); replaying a recorded action list as a skill.

## 8. Open questions for Michael

1. **Signing.** Do you have, or want, an Apple Development certificate for your own builds? Without a stable signature, Accessibility and Screen Recording have to be granted again after every rebuild. It does not block PR 1 (you can re-grant while testing), but it makes daily use painful.
2. **First app.** Calculator is proposed for PR 1 because its tree is clean and the result is easy to check. TextEdit or Notes would be a more useful second.
3. **Default approval.** Ask before every action (proposed) or only risky ones?

## Sources

- [Ollama: qwen3-vl](https://registry.ollama.ai/library/qwen3-vl): sizes, GUI operation and grounding.
- [Holo3.1: Fast & Local Computer Use Agents](https://huggingface.co/blog/hcompany/holo31) and [Holo-3.1-9B model card](https://huggingface.co/Hcompany/Holo-3.1-9B): sizes, Qwen 3.5 base, Apache 2.0, GGUF.
- [Ollama community tag ahmadwaqar/holo-3.1](https://ollama.com/ahmadwaqar/holo-3.1).
- [UI-TARS-1.5-7B](https://huggingface.co/ByteDance-Seed/UI-TARS-1.5-7B) and [GGUF builds](https://huggingface.co/Mungert/UI-TARS-1.5-7B-GGUF).
- [Microsoft Fara1.5 (MarkTechPost summary)](https://www.marktechpost.com/2026/05/22/microsoft-releases-fara1-5-a-family-of-browser-computer-use-agents-4b-9b-27b-that-outperform-openai-operator-and-gemini-2-5-computer-use-on-online-mind2web/): browser-only.
- [Apple forums: ad-hoc signed app loses Screen Recording after update](https://developer.apple.com/forums/thread/795739) and [ScreenCaptureKit permissions lost after every build](https://developer.apple.com/forums/thread/819406).
- [Computer use landscape, Sep 2026](https://lagindicator.com/dev-tools/computer-use-landscape-2026-09-07/): TCC gates, AX vs CGEvent input, secure text fields.
- Rust AX bindings: [axuielement](https://docs.rs/crate/axuielement/latest), [xa11y](https://docs.rs/crate/xa11y/0.9.1).
