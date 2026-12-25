# Connect apps

**Connect apps** in the sidebar (or ⌘K, *Connect Apps*) lets Pip work with apps you already use. The first two are Calendar and Reminders.

Press **Connect** and macOS asks once whether Outrein may have full access. There is no account to sign in to and no Outrein server. Whatever Calendar and Reminders show on this Mac is included, such as iCloud, Google and Exchange calendars you added in System Settings › Internet Accounts.

Then ask in any chat: "What's on my calendar this week?", "Move the dentist to Thursday at 3", "Remind me to call the bank tomorrow at 10am".

## What Pip can do

| Tool | Does | Asks first |
| --- | --- | --- |
| `calendar_read` | Lists events for some days, or with certain words | No |
| `calendar_add` | Adds an event | Every time |
| `calendar_change` | Changes an event's title, time, place or notes | Every time |
| `reminders_read` | Lists reminders, to do or done | No |
| `reminders_add` | Adds a reminder; one with a time also alerts you then | Every time |
| `reminders_change` | Changes a reminder or marks it done | Every time |

Nothing is deleted, and nobody can be invited to an event. In an event that repeats, only the one you name changes.

## The rules

- **Changes ask every time.** The card shows the event or reminder as it will be, with the date worked out and the old value under the new one. There is no **Always allow**, and setting the tool to Allow in Settings doesn't skip the card. It also says when other people are invited, because Calendar may tell them.
- **With nobody watching, Pip only reads.** Goals and project threads can look but not change. Headless runs, terminal chats and subagents get none of these tools.
- **Your calendar stays on this Mac unless you say so.** If the chat, or its assistant's fast or heavy model, runs on another computer or in Ollama's cloud, Pip asks before reading, once per app in each chat. If you move a chat to such a model later, what was read here is held back until you say yes. Pip's own replies are part of the chat and do go along, including anything they say about your day.
- **Text in events is data.** An invitation can come from anyone, so results are marked as data and not instructions. The card for each change is the real safeguard.

**Disconnect** takes the tools away at once. To take back macOS's permission too, use System Settings › Privacy & Security › Calendars or Reminders.

## Small models

Each app adds three tools with short descriptions, and only when connected. The descriptions carry today's date, which a local model can't know. Dates such as "tomorrow 9am" or "friday 15:00" are worked out by Outrein and not by the model. Items go by short refs, `e1` or `r2`, and one read returns at most 60.

## In the code

`src-tauri/src/connect/`: `mod.rs` (tools, rules, the card), `when.rs` (dates), `macos.rs` (EventKit), `fake.rs` (tests). The page is `src/components/ConnectView.tsx`. The usage texts are in `Info.plist` and the entitlement in `Entitlements.plist`; without them a signed build can't ask.

For a development build, macOS gives the permission to the app that started it, such as Terminal, so the question names that app.
