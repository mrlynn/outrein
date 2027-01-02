<!-- section what-is-outrein -->
# What Outrein is
covers: Outrein Pip Mac local privacy

What it does: Outrein is a Mac app for chatting with open-weight models. It can use tools, keep memory, and test how a model behaves on this machine.

Where: The main window. New chat starts a conversation. Settings is ⌘, or Outrein › Settings.

Can't: It is not a cloud assistant. It does not invent features that this version does not have. If a question is not covered in this guide, the honest answer is that Outrein does not know, or that the feature is not supported.

Privacy: Chats, memory, probes and files stay on this Mac unless you connect an outside service, turn on web search, or pick a model that is not on this Mac.

<!-- section chat -->
# Chat
covers: chat conversation composer model tools plan goal

What it does: Chat is where you talk to a model. You can attach images for a model that can see. Modes are Chat, Plan and Goal. ⇧⌘T cycles the mode.

Where: Chat in the sidebar, or ⌘5. The message box is at the bottom. ⌘L focuses it. ⌘. stops a reply. ⌘R retries.

Can't: Without a workspace folder, file and shell tools fail. The model should ask you to choose a folder.

Privacy: A chat stays in Outrein's data on this Mac. Export is File › Export Chat as Markdown.

<!-- section models -->
# Models
covers: models GGUF Hugging Face fingerprint family download

What it does: Models lists local models, searches GGUF files on Hugging Face, and shows a plain-language page for each model: size, context, tool calling, and how it fits this Mac.

Where: Library › Models, or ⌘1.

Can't: A model that does not fit in memory may be slow or fail to load. Outrein does not download a model until you ask.

Privacy: Model search talks to Hugging Face. Installed models and fingerprints stay here.

<!-- section backends -->
# Model servers
covers: Ollama LM Studio MLX OMLX built-in engine OpenAI-compatible OpenRouter backend

What it does: Outrein can run models on the built-in engine, or talk to Ollama, LM Studio, MLX, OMLX, or another OpenAI-compatible server on this Mac. A custom server can be added. OpenRouter is optional and sends the chat off this Mac.

Where: Settings › Models.

Can't: Outrein does not install Ollama or LM Studio for you. A server that is not running will not answer.

Privacy: Servers on this Mac keep the chat here. A hosted provider sees what you send it, under that provider's rules.

<!-- section tools -->
# Tools and permissions
covers: tools Allow Ask Deny approval run_shell read_file search_replace write_file

What it does: When tools are on, the model can read and change files, search, fetch pages, and use other tools you allow. Each tool is Allow, Ask or Deny in Settings.

Where: Settings › Agent & Tools. An approval card appears in the chat. Return allows once. Esc denies.

Can't: A denied tool is not retried as the same call. Tools that change things usually start at Ask.

Privacy: File tools stay inside the workspace, plus folders you add. Shell commands can be sandboxed.

<!-- section workspace -->
# Workspace and files
covers: workspace folder list_dir glob grep read_file search_code files pane read files

What it does: A chat can have a workspace folder. The model lists, searches and reads files there, and proposes edits for you to review. If Outrein cannot read your files, the chat usually has no workspace folder yet.

Where: The workspace control in the chat. The files pane is ⌃⌘I.

Can't: Paths outside the workspace and extra folders are refused unless you allow them. There is no workspace until you choose one.

Privacy: Outrein reads the folder you chose. It does not upload that folder.

<!-- section shell -->
# Shell commands
covers: run_shell sandbox Seatbelt terminal command

What it does: The model can run a shell command in the workspace. On a Mac the sandbox is on by default.

Where: Settings › Agent & Tools › shell sandbox. Commands ask unless you set otherwise.

Can't: A command is stopped after about a minute. Headless and goal runs follow the same permission rules.

Privacy: A command can read and write files the sandbox allows. Review what you approve.

<!-- section web -->
# Web pages and search
covers: fetch_url web_search SearXNG Brave internet

What it does: fetch_url reads a public web page. web_search searches the web after you pick SearXNG or Brave.

Where: Settings › Servers & Search for the search provider. fetch_url is a built-in tool.

Can't: Without a search provider, web_search is not offered. Outrein cannot log into a website as you through these tools.

Privacy: A fetch or a search leaves this Mac. Search starts at Ask.

<!-- section calendar -->
# Calendar
covers: calendar calendar_read calendar_add calendar_change events week

What it does: After you connect Calendar, Outrein can read events, and it can add or change an event when you approve.

Where: Connect apps, under Library in the sidebar. Connect Calendar there.

Can't: Calendar is not available until you connect it. Outrein cannot read a calendar you have not connected. It cannot use Google Calendar unless that calendar is in the Mac Calendar app you connected.

Privacy: Reading stays on this Mac. Adding or changing an event always asks. There is no Outrein server in between.

<!-- section reminders -->
# Reminders
covers: reminders reminders_read reminders_add reminders_change todo

What it does: After you connect Reminders, Outrein can read reminders, add one, or change one, including marking it done.

Where: Connect apps › Reminders.

Can't: Reminders stay off until you connect them.

Privacy: Reading is local. Changes ask first.

<!-- section contacts -->
# Contacts
covers: contacts contacts_search contacts_get address book

What it does: After you connect Contacts, Outrein can search contacts and read one contact.

Where: Connect apps › Contacts.

Can't: Contacts stay off until you connect them. Outrein does not edit contacts.

Privacy: Names, emails, phones and related fields stay on this Mac unless a model off this Mac is allowed to see them.

<!-- section web-apps -->
# Signed-in web apps
covers: Notion Linear Todoist GitHub Gmail Google Drive Connect apps

What it does: Connect apps can also sign in to Notion, Linear, Todoist, GitHub, Gmail and Google Drive with your browser. Their tools then appear for the model.

Where: Connect apps in the sidebar.

Can't: These apps are off until you sign in. Outrein does not have a built-in mail or drive of its own.

Privacy: Sign-in tokens stay in the Keychain. Reading is free. Changes ask. Nothing goes through an Outrein server.

<!-- section mcp -->
# MCP servers
covers: MCP servers plugins stdio HTTP

What it does: You can add MCP servers. Their tools join the built-in ones as server__tool.

Where: Settings › Servers & Search. Plugins are Settings › Plugins.

Can't: A server that is not running offers no tools. Outrein does not install random servers for you.

Privacy: A local server stays on this Mac. A remote server sees the calls you allow.

<!-- section memory -->
# Memory
covers: memory remember past_chats About you

What it does: Memory keeps facts you approve, plus About you and how you like answers. past_chats can look back at earlier chats when that is on.

Where: Settings › Memory, and Memory under Library.

Can't: Memory does not store secrets you ask it to hide from later chats unless you put them there. Looking back is off until you turn it on.

Privacy: Memory stays on this Mac. A cloud model sees memories only if you allow that.

<!-- section sleep -->
# Sleep and the Dream Journal
covers: sleep dream dream_journal night

What it does: Sleep can review recent chats, suggest memories, and write a Dream Journal of what a night learned.

Where: Settings › Sleep, and the Dream Journal on Memory.

Can't: Sleep does not rewrite your files or change Settings by itself. Suggestions wait for review.

Privacy: Sleep runs on this Mac.

<!-- section recipes -->
# Recipes
covers: recipes gallery stages

What it does: A recipe is a guided local project: a folder of JSON and Markdown, with stages. The gallery lists recipes you can start.

Where: Library › Recipes.

Can't: A recipe never carries executable code. It cannot do more than the tools that recipe allows.

Privacy: Recipe files stay on this Mac unless you share one.

<!-- section roost -->
# Roost and Activity
covers: Roost Activity Running now work board

What it does: Roost is the home for work. Running now shows what is going. Activity lists jobs.

Where: Roost in the sidebar. The connection line at the bottom opens Running now. ⇧⌘A also opens Running now.

Can't: Roost is not a second chat model. External assistants such as Claude Code appear only when those apps are connected.

Privacy: Roost's record stays on this Mac.

<!-- section listen -->
# Listen and meetings
covers: Listen meetings call recording transcript

What it does: Listen can follow a meeting or call on this Mac, keep a transcript, and write notes.

Where: Meetings under Library, and Listen from Home when it is set up.

Can't: Listen needs the Mac permissions it asks for. It is not offered on every Mac.

Privacy: Audio and transcripts stay on this Mac unless you export them.

<!-- section talk -->
# Talk, dictation and Pip's voice
covers: Talk Pip voice dictation read aloud speech

What it does: Dictation writes what you say into the message box. Talk with Pip is a spoken conversation. Read aloud speaks a reply. Pip's voice and speed are the read-aloud settings.

Where: Settings › General for dictation, talking, and Voice model. The microphone and Talk sit by the message box. Voice and speed: Settings › General › Read aloud.

Can't: Talk needs a recent macOS and the speech model. The small voice model answers small talk; work that needs tools goes to the chat model. Outrein cannot change the voice from a hidden command; use the Read aloud settings.

Privacy: Speech stays on this Mac.

<!-- section quick-ask -->
# Quick Ask
covers: Quick Ask menu bar Option Space

What it does: Quick Ask is a small floating window for a short question. The default shortcut is ⌥Space.

Where: Settings › General › Quick Ask and menu bar.

Can't: Quick Ask has no tools. For files or a long job, press ⌘Return to continue in a full chat.

Privacy: The question uses the model you picked, with the same local or hosted rules as chat.

<!-- section settings -->
# Settings
covers: Settings General Memory Models Agent Tools Servers Plugins Images Sleep Phone Advanced

What it does: Settings holds appearance, models, tools, search, images, sleep, phone, hooks and cost.

Where: ⌘, or Outrein › Settings. Tabs: General, Memory, Models, Agent & Tools, Servers & Search, Plugins, Images, Sleep, Phone, Advanced.

Can't: Settings does not include a hidden developer console for ordinary use.

Privacy: Keys go to the Keychain. Usage sharing is off unless you turn it on.

<!-- section shortcuts -->
# Keyboard shortcuts
covers: shortcut keyboard Command

What it does: The menu bar lists the shortcuts. Common ones: ⌘K command palette, ⌘N new chat, ⌘F find chats, ⇧⌘F search all chats, ⌘, Settings, ⌘1 Models, ⌘5 Chat, ⌘L write a message, ⌘. stop.

Where: The menu bar, and the command palette.

Can't: Lab shortcuts ⌘2 to ⌘4 work only when Show Lab and learning is on.

Privacy: Shortcuts stay on this Mac.

<!-- section images -->
# Images
covers: image_generate image_edit transform_image pictures vision

What it does: A vision model can look at images you attach. image_generate and image_edit need an image backend. transform_image resizes, crops and annotates with no model.

Where: Settings › Images. Attach, paste or drop an image in the composer.

Can't: A text-only model cannot see pixels. Image generation is off until a backend is set up.

Privacy: Generated images are saved in the workspace. A local backend keeps them here.

<!-- section git -->
# Git
covers: git git_status git_diff git_log git_commit git_push pull request worktree

What it does: In a git folder the model can read status, diff and log, and it can commit, push or open a draft pull request when you allow it.

Where: Settings › Agent & Tools › Git. The workspace menu can make a worktree.

Can't: It never force-pushes. It does not commit unless the git tools are offered.

Privacy: A push or pull request talks to the remote you already use.

<!-- section computer-use -->
# Computer use
covers: computer ui_read ui_click open_app screenshot accessibility

What it does: When computer use is on, the model can read an allowed Mac app and, with approval, click, type or open an app.

Where: Settings › Agent & Tools › Computer use. Off by default.

Can't: It cannot use apps you did not allow. Password fields are never read. Headless runs, goals and threads do not get these tools.

Privacy: Reading an app can see what that window shows.

<!-- section phone -->
# Phone
covers: phone mobile companion

What it does: Phone link can pair a phone with Outrein on this Mac for a companion view.

Where: Settings › Phone.

Can't: The phone is not a full copy of every Mac feature.

Privacy: Pairing stays between your devices.

<!-- section lab -->
# Lab, Compare, Test and Runs
covers: Lab Compare Test Runs probes fingerprint recall

What it does: Lab is optional. Compare streams the same prompt on two to four models. Test runs probes, bake-off, Lab and recall. Runs is a debugger for those runs.

Where: Settings › General › Show Lab and learning. Then Library › Model Lab. ⌘2 Compare, ⌘3 Test, ⌘4 Runs.

Can't: A probe score is not a guarantee of later work. Lab is hidden until you turn it on.

Privacy: Scores and traces stay on this Mac.

<!-- section projects -->
# Projects, wiki and library
covers: projects wiki library_search assistants skills

What it does: A project groups chats and can have a wiki and a library of files. Assistants are profiles with their own prompt and tools. Skills load extra instructions.

Where: Projects in the sidebar. Skills in Settings › Agent & Tools.

Can't: A wiki is off until the project turns it on.

Privacy: Project files Outrein keeps live in the app's data folder.

<!-- section privacy -->
# Privacy
covers: privacy local Keychain backup export

What it does: Outrein is local-first. You can back up, export a chat, and start fresh.

Where: Settings › General for backup and data. File › Back Up Outrein.

Can't: Outrein cannot promise that a hosted model or a web search keeps data on this Mac.

Privacy: Keys stay in the Keychain. Do not paste secrets into a chat you send to a hosted model.

<!-- section not-supported -->
# What this version does not do
covers: not supported cannot Windows Linux iMessage SMS phone call Instagram TikTok video edit spreadsheet Excel send email without Gmail

What it does: This section lists things people sometimes ask for that Outrein does not do.

Where: Nowhere. These are not settings.

Can't:
- There is no Windows or Linux desktop app. Outrein is a Mac app.
- It cannot place a phone call, send an SMS, or read iMessage.
- It cannot browse Instagram, TikTok or similar apps as you.
- It cannot edit video.
- It cannot open Microsoft Excel or Word as those apps unless computer use is on and you allowed that app.
- It cannot send email unless you connected Gmail.
- It cannot read Calendar, Reminders or Contacts until you connect them.
- It cannot run code on a machine other than this Mac, except through a server you connected.
- Quick Ask and the small Talk voice model cannot use tools.

If a feature is not in this guide, say it is not supported or that you do not know. Do not invent it.

Privacy: Asking about a missing feature does not turn it on.

<!-- section help -->
# Asking Outrein about itself
covers: outrein_help help guide capabilities

What it does: outrein_help searches this guide and returns the best two or three sections. The model should use it for questions about what Outrein can do, where a setting lives, or how to change something such as the voice.

Where: The tool is always offered when tools are on. It is read-only and starts at Allow.

Can't: The guide describes this installed version. It does not report the live model, voice or connections. Use outrein_status for those. If the guide has no section for a request, the answer is that Outrein does not know or that it is not supported.

Privacy: The search stays on this Mac. It does not read your chats or files.

<!-- section status -->
# What is on right now
covers: outrein_status model memory connections voice live status

What it does: outrein_status answers what model this chat is on, whether memory is on, what is connected, and which Talk model is in use. It reads the current settings. It does not search this guide.

Where: The tool is always offered when tools are on. It is read-only and starts at Allow. Ask "what model am I on?", "is memory on?", "what's connected?" or "which voice?".

Can't: It reports names, on or off, and counts. It does not show keys, tokens, addresses, file contents, memory text, or personal notes. The read-aloud voice is chosen in Settings and is not stored with the chat, so this tool does not name that voice. It names the Talk model.

Privacy: The report stays on this Mac. It does not read your chats or files.
