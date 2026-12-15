# Computer use

The agent can read another Mac app that is open on your screen and press its buttons. It is off by default. This is part 1 of [the plan](plan-computer-use.md). The agent reads the accessibility tree and presses controls with `AXPress`. It can't type, move the mouse, take screenshots or open apps yet.

## Turning it on

1. Settings › Agent & Tools › Computer use › **Let the agent use other apps**.
2. **Open Privacy Settings** and switch on OpenHarness under Accessibility. macOS ties this to the app's signature. Builds are ad-hoc signed, so after each rebuild you may have to switch it off and on again.
3. Optionally allow an app in every chat (pick it from the open apps). Otherwise the agent asks the first time it wants an app in a chat: **Allow once**, **Allow for this chat**, **Always allow** or **Deny**.

## Tools

| Tool | Default | What it does |
|---|---|---|
| `ui_read(app, filter?, menus?)` | Allow | A numbered outline of the app's windows, such as `[e6] button "7"`. Refs stay the same across reads while the element stays put. Up to about 3,000 tokens. Use `filter` to narrow a long window. |
| `ui_click(ref)` | Ask | Presses the element and reports what changed, such as `[e1] text "0" → text "7"`. |

## Safety

- Password fields are listed without their value.
- These are never usable, whatever you allow: OpenHarness itself, System Settings, Keychain Access, Passwords, terminals (Terminal, iTerm, Ghostty, Warp, kitty, Alacritty, WezTerm), Script Editor, Automator, Shortcuts, Installer, and password managers. The list is `computer::NEVER`.
- Not offered to goals, project threads, subagents or headless runs.
- While a chat is using an app, the menu bar says so and has **Stop Using Apps**, and **Esc anywhere** stops the run.

## Testing on a Mac

The macOS test drives the real Calculator. Run it from a terminal app that has Accessibility access:

```sh
cd src-tauri
cargo test --lib computer::mac_e2e -- --ignored --nocapture
```

Preview screens: `?preview=1#computer-ask`, `#computer-press`, `#computer-run`, `#computer-use` (add `&trusted=1` for the granted state).
