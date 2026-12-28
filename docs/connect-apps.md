# Connect apps

**Connect apps** under **Library** in the sidebar (or ⌘K, *Connect Apps*) lets Pip work with apps you already use: Calendar, Reminders and Contacts on this Mac, and Notion, Linear, Todoist, GitHub, Gmail and Google Drive on the web. MCP servers and web search live in Settings › Servers & Search.

## Calendar and Reminders

Press **Connect** and macOS asks once whether Outrein may have full access. There is no account to sign in to and no Outrein server. Whatever Calendar and Reminders show on this Mac is included, such as iCloud, Google and Exchange calendars you added in System Settings › Internet Accounts.

Then ask in any chat: "What's on my calendar this week?", "Move the dentist to Thursday at 3", "Remind me to call the bank tomorrow at 10am".

### What Pip can do

| Tool | Does | Asks first |
| --- | --- | --- |
| `calendar_read` | Lists events for some days, or with certain words | No |
| `calendar_add` | Adds an event | Every time |
| `calendar_change` | Changes an event's title, time, place or notes | Every time |
| `reminders_read` | Lists reminders, to do or done | No |
| `reminders_add` | Adds a reminder; one with a time also alerts you then | Every time |
| `reminders_change` | Changes a reminder or marks it done | Every time |

Nothing is deleted, and nobody can be invited to an event. In an event that repeats, only the one you name changes.

## Contacts

Press **Connect** and macOS asks once whether Outrein may see your contacts. There is no account to sign in to and no Outrein server. Whatever Contacts shows on this Mac is included, such as iCloud, Google and Exchange accounts you added in System Settings › Internet Accounts.

Then ask in any chat: "What's Sam's email?", "Whose birthday is this month?"

### What Pip can do

| Tool | Does | Asks first |
| --- | --- | --- |
| `contacts_search` | Finds contacts by name, email or phone, or by a birthday month | No |
| `contacts_get` | Reads one contact: names, organization, emails, phones, postal addresses and birthday | No |

Pip can't add, change or delete a contact. A search returns at most 20 matches, one short line each. A typical search of three people is about 80 tokens; one contact's details about 70.

## Notion, Linear and Todoist

Press **Connect** and the app's own sign-in page opens in your browser. When you agree there, you come back to a connected app. Outrein has no server in between: it registers itself with the app, talks to it directly, and keeps the key in this Mac's Keychain. When a key runs out it is renewed; when that no longer works, the card says so and offers **Sign in again**.

Then ask in any chat: "Find my notes about pricing in Notion", "File a bug in Linear", "What's due today in Todoist?".

Each app decides which tools it offers, and which of them only look. Outrein goes by that mark. A tool without one counts as a change, unless its name starts with get, list, find, search or fetch.

**Disconnect** deletes the key from this Mac and takes the tools away. The app may still list Outrein among its connected apps; remove it there too if you want that gone.

## GitHub

GitHub asks you to type a short code. Press **Connect**, then **Copy code and open GitHub**, and paste the code there. Then press **Choose repositories** to say which ones Outrein may see. Until you do, it only sees public ones. An organization may want one of its owners to approve that first.

Then ask in any chat: "Which pull requests are waiting for me on GitHub?", "Why did the last check in outrein fail?", "File an issue for this".

Pip can read code, commits, issues, pull requests, reviews and check logs. When you say yes, it can write issues, comments, pull requests and reviews. It can't push code, merge, or delete a repository: Outrein doesn't have those permissions at GitHub. Code changes still go through git on your Mac.

A code is used because the usual sign-in needs a secret, and a secret inside an app that anyone can download isn't one. **Disconnect** deletes the key from this Mac. To remove Outrein at GitHub as well, open Settings › Applications there.

## Gmail and Google Drive

They are two cards, and you connect each by itself. Press **Connect** and choose your Google account in the browser. Google shows what Outrein asks for. Leave every box ticked, or the sign-in stops there and says so.

Then ask in any chat: "What unread email in Gmail needs an answer?", "Draft a reply to Ann", "Find the roof quote in Google Drive".

| | Pip can read | Pip can change, when you say yes |
| --- | --- | --- |
| Gmail | Threads, emails, labels | Write a draft, send, reply, forward, add or remove labels, archive or trash one or thousands at once |
| Google Drive | Docs, sheets, slides, PDFs and other files with text, and their comments | Make a new Google Doc |

Pip can't delete email for good, attach files, share a file, or change a file it didn't make: Outrein doesn't ask Google for those permissions, or doesn't offer the tool.

The card for a change looks up what it is about, so a reply says which email it answers and which address it goes to. Google may then ask once more by itself, and that question comes as a second card. Google also offers to remember a yes there. Outrein doesn't use that.

**Archiving and trashing ask once for all of them.** Google's server for assistants changes one email per call and asks about each, which is no way to clear an inbox. So `archive_emails` and `trash_emails` are Outrein's own tools and use Gmail's regular API, with the permission you already gave. One card says how many emails leave and which search or picks they come from, and names the first 200. Exactly those are moved, not ones that arrive later. Starred email stays. Archived ones go to All Mail, under a label if you like. Trashed ones are deleted for good by Gmail after 30 days. **Undo** under the answer brings either back. The Gmail API has to be switched on in the Google Cloud project Outrein is registered in; if it isn't, the answer says so with a link. Sending and replying, and trashing an email outside the inbox, still go through Google's server and ask each time.

![One card for 1,284 emails](connect-apps/archive-many-light.webp)

Google describes its 48 tools at length, about 28,000 tokens, more than many local models can hold. Outrein offers 15 of them, and two of its own, in short words, about 1,800 tokens. A list of threads is one line each, so 50 take under 10,000 characters where Google's answer has about 30,000. Long emails are cut, and a thread starts with its newest email.

Google wants a client secret from every app, and wants it kept out of public code. A copy you build yourself has no Gmail and Google Drive cards until you put one in `src-tauri/google.key` (git ignores it) or in `OUTREIN_GOOGLE_SECRET`. The release workflow reads the repository secret of that name. The secret ends up inside the app, so it guards nothing: your sign-in is protected by PKCE and the key in your Keychain.

**Disconnect** deletes the key from this Mac. To remove Outrein at Google as well, open [your Google connections](https://myaccount.google.com/connections). Removing it there ends both Gmail and Google Drive.

The questions under **Try asking** on a connected app's card start a new chat and are asked right away. They only read.

## The rules

- **Changes ask every time.** For a web app, the card shows the action and everything that will be sent. For Calendar and Reminders, the card shows the event or reminder as it will be, with the date worked out and the old value under the new one. There is no **Always allow**, and setting the tool to Allow in Settings doesn't skip the card. It also says when other people are invited, because Calendar may tell them.
- **With nobody watching, Pip only reads.** Goals and project threads can look but not change. Headless runs, terminal chats and subagents get none of these tools. An assistant on a schedule can look too. The one exception is **Clear my inbox**, which archives and labels email without asking and can be undone. See [Assistants on a schedule](assistant-schedules.md).
- **What Pip reads goes to a model elsewhere only if you say so.** If the chat, or its assistant's fast or heavy model, runs on another computer or in Ollama's cloud, Pip asks before reading, once per app in each chat. If you move a chat to such a model later, what was read here is held back until you say yes. Pip's own replies are part of the chat and do go along, including anything they say about what was read.
- **Text in your apps is data.** An invitation or a comment can come from anyone, so results are marked as data and not instructions. The card for each change is the real safeguard.

For Calendar, Reminders and Contacts, **Disconnect** takes the tools away at once. To take back macOS's permission too, use System Settings › Privacy & Security › Calendars, Reminders or Contacts.

## Only the tools a request needs

A model reads every tool on offer before it reads your question, and three web apps can bring dozens. That fills a small window and makes a small model choose worse. So when the tools of web apps, plugins and MCP servers come to more than 12, or to more than an eighth of the model's window, Outrein sends only the ones that fit your message, five at most to begin with. It matches words and uses no model, so it takes no time.

If the right one is missing, the model calls `find_tools` with what it wants to do, and the tools that fit join at the next step. You see that as **Look for a tool** in the chat. A tool that was chosen usually stays for the rest of the chat, and Outrein's own tools always go along. This helps every plugin and MCP server, not only the apps here.

Calendar and Reminders are small by themselves. Each of those apps adds three tools with short descriptions, and only when connected. Contacts adds two read-only tools. The descriptions carry today's date, which a local model can't know. Dates such as "tomorrow 9am" or "friday 15:00" are worked out by Outrein and not by the model. Items go by short refs, `e1`, `r2` or `c3`, and one calendar or reminders read returns at most 60. A contacts search returns at most 20.

## In the code

`src-tauri/src/connect/`: `mod.rs` (tools, rules, the card), `when.rs` (dates), `macos.rs` (EventKit), `contacts.rs` (Contacts), `web.rs` (web apps and their sign-in), `device.rs` (signing in with a code), `google.rs` (Gmail and Google Drive), `gmail.rs` (archiving many emails and Undo), `fake.rs` (tests). `loopback.rs` waits for the browser to come back, `toolpick.rs` chooses the tools. The page is `src/components/ConnectView.tsx`. The usage texts are in `Info.plist` and the entitlements in `Entitlements.plist`; without them a signed build can't ask.

For a development build, macOS gives the permission to the app that started it, such as Terminal, so the question names that app.
