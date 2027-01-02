# Roost

**Roost** is the home for work: what needs you first, then each project's day. It has its own row in the sidebar, above **Library**, with a dot when something needs you or has finished since you last looked.

It shows Outrein's own work, Claude Code's and Codex's sessions and your pull requests on GitHub when you turn them on, and any tool that leaves [notes](#notes-from-other-tools).

Each assistant has a round token. Outrein's own work keeps its bird. Grok Bot shows its official mark, unaltered, in black on a light window and white on a dark one. Claude Code, Codex, Cursor, Copilot and any other tool keep two letters, because those owners' brand rules do not clearly allow the logo here, or the permitted file would not stay readable at that size. The assistant's name stays beside the token, or in the name of the button. The files ship with the app. The logos belong to their owners and do not mean they endorse Outrein. See [third-party logos](third-party-logos.md).

Preview: `?preview=1#roost`, `?preview=1#roost-board`, `?preview=1#roost-table`, `?preview=1#roost-table-many`, `?preview=1#roost-card`, `?preview=1#roost-live`, `?preview=1#roost-live-card`, `?preview=1#roost-others`, `?preview=1#roost-answer`, `?preview=1#roost-connections`, `?preview=1#roost-hand`, `?preview=1#roost-clouds`, `?preview=1#roost-quiet`, `?preview=1#what-needs-me`.

## Today

- **The headline** counts what needs you, and the line under it says where to start. No model writes it.
- **The branch.** Outrein always has a perch. Each of your assistants with work today has one too. Click a perch to see only that one, and click it again to see everything.
- **Needs you.** The longest wait is on top. Pull requests come after everything else, because no assistant stands still for them. **Allow** and **Deny** are there when the question can be answered in place. A recipe offers **Approve** or **Resume**. **Open** goes to the chat or page. A few things have no start time, such as the Dream Journal, and sit last.
- **Projects today.** A lane for each assistant in each project, from the first work today until now. Green is finished, amber is working, and the striped part is time spent waiting for you. Failed and stopped work have marks of their own. Click a stretch to open it. Another tool's work goes to the project whose folder or repository it is in. If there is none, it goes under its own folder's name. The rest is under **Other work**. Dashed work hasn't been heard from: the tool stopped answering, so Roost doesn't claim to know how it ended.
- **All activity** opens the full list, with search, **Stop**, **Retry** and older days. See [Activity](activity.md).
- **Today**, **Board** and **Table** switch between this page, the [board](#board) and the same cards [as a table](#table). Roost opens on the one you used last.
- **Connections** says where all of it comes from. See [below](#connections).

Clearing finished work under All activity takes it off Roost too.

## When something waits

**Notifications.** When something begins to wait for you and Outrein's window isn't in front, a macOS notification says who needs you and for which work. It comes after 15 seconds, so you don't get one for what you answer at once, and once for each wait. It never says what is asked, because macOS keeps notifications. What already waited when Outrein opened isn't told. Each source under **Connections** has a switch. It is off for GitHub until you turn it on, because no assistant stands still for a pull request. **Settings › General** turns off all of them.

**The menu bar.** Sessions of other tools that wait are under **Needs You** in Pip's menu too, without a notification's delay. Click one to go to it. Pull requests aren't listed there.

**Ask Pip.** Type "What needs me?" in any chat, or "Who is waiting for me?" or "What are my assistants doing?". Roost answers by itself, without a model, so it works with every model and can't be made up. Under the answer is what waits at this moment, to allow, open or go to. Only the newest answer in a chat shows that. In Quick Ask you get the answer in words.

The words have to be the whole message. "What needs my attention?" counts only as the first message of a chat, because later it can be about something you said before. The chat keeps how many things waited, for whom, and what the work is called. It doesn't keep what was asked. A model in the cloud doesn't get the names of the work, unless you let it look at other chats. Names of pull requests aren't kept either, because anyone can write those.

## Board

The same work on cards, in the stage it has reached:

| Column | What is in it |
| --- | --- |
| **Ideas** | Your own cards, and open issues. |
| **Ready** | What you want next. Drag a card there, or use its arrow. |
| **Working** | An assistant is at work on it, its branch is on GitHub without a pull request, or its pull request is a draft. |
| **Checking** | Its pull request is open, or it is a draft that an assistant left when it was done with what you started here. |
| **Done** | The issue was closed as completed, the pull request merged, or you marked your card as done, today. |

Cards move by themselves, except between **Ideas** and **Ready**. Roost never changes anything on GitHub, and nothing starts when you move a card. The two gates mark where work waits for your yes: before it starts, and before it merges.

A card that needs you turns amber and goes to the top of its column. You can answer there, as on Today.

**Filter.** One **Filter** button opens a panel: several projects, a stage, an assistant and its job (builds, tests or reviews), a kind (issue, your own card, pull request or session), whether it needs you, is being worked on now or neither, and how recent its last activity is. What is on shows as a chip next to the button, which clears on its own; **Clear all** clears every one, and the count beside them says how many cards are left. When nothing matches, the note under the button says which filters did it. Filters survive a restart.

**Finding a card.** A column shows its first eight cards, and **Show all** shows the rest. **Find a card** above the board searches every column for a title or a number, such as `217`.

Cards show their stage, a two-line preview of local task details, and the chosen build, test and review crew on unfinished tasks. Current activity and review evidence stay alongside those assignments. Click a task title to open its detail panel on the right; the board keeps its filters and scroll position underneath. On narrow windows the panel fills the screen. **Back to the board** or Escape closes it and returns keyboard focus to the card. Escape inside an assignment menu closes that menu first.

The panel brings together the task brief, current activity, proof, assignments and the task's path across the board. For GitHub tasks, **Open on GitHub** leads to the full description and acceptance criteria. Missing test or review evidence is shown explicitly. Choosing an assistant still starts nothing; the existing Start confirmation shows the exact task before launching it.

Assistive technology announces the panel as the **Task details** modal dialog. Closing it returns focus to the task's current title, even after a column change. If that title is no longer visible, focus returns to the board heading.

**Your own cards.** **New card** under **Ideas** writes down anything you want done: a title, details, and a project if you like. It needs no GitHub, and GitHub never sees it. Each card has a name, such as `roost-7`. A session or a pull request belongs to it when its branch or its title has that name, such as `roost-7-print-labels`. **Copy the task** gives your details and that branch. A card for a project takes only work from that project.

Your card is done when its pull request merges and no other one for it is open. That is found for a week after the merge. For everything else, open the card and choose **Mark as done**. A finished card leaves the board the next day. You can also change a card or delete it there.

**Which issues.** With [GitHub](#github) shown, the board has the open issues of repositories that you can write to: those of your projects' folders, and those Claude Code, Codex or another tool worked in during the last 14 days. It takes the 50 that changed last in each, for up to 10 repositories, and issues assigned to you anywhere. Your open pull requests without an issue get cards too, and so does work that belongs to neither. Without GitHub, the board has only what the assistants are doing now.

**How a card finds its work.** A pull request belongs to the issue that GitHub says it closes. One of yours that closes nothing belongs to the issue its branch is named after. A session belongs to an issue or a pull request in the same repository when one of these is true:

- it is on the branch of the pull request
- its branch is named after the issue, such as `12-sort-seeds` or `fix/issue-12`
- its title has the number in it, as `#12`

A branch on GitHub belongs to a card by the same names. That is how you see the work of an assistant in the cloud before it opens a pull request. The card says when the last commit was made, and **Make a pull request** opens GitHub's form, filled in, for you to send. A branch counts when it is in the repository itself, where only people with write access can push, its last commit is from the last 14 days, and it never had a pull request. Roost reads up to 500 branches in each repository. A branch without a card's name is listed under [Latest activity](#what-is-going-on-now).

Everything else would be a guess, so such a session gets a card of its own. When it ends without a pull request, the card goes back to where it was.

### Table

**Table** shows the cards of the board as rows, for when you want to scan, compare or sort many at once. It uses the same cards, stages, filters and search, and changes as often as the board does. Each row has the card's stage, what goes on now, its last activity, project and kind, who builds, tests and reviews it and how far they are, its pull request and its branch.

- **Order.** What needs you is on top, the longest wait first, then live work, then the latest activity. Click a column's name to sort by it, and again to turn it around. **Needs you first** goes back. Roost remembers the order.
- **What isn't known** says so, such as **None seen** or **Not known**, and stays at the end whichever way you sort.
- **Faded assistants** were chosen for a job and haven't begun it.
- **Branches without a card** are rows too, when their last commit is from the last 14 days. They have no stage, so a filter on stage, job, kind or state leaves them out. Click one to open it on GitHub. They take the place of **Latest activity**, which the table doesn't have.
- **To act**, click a title for the same panel as on the board. What needs you can be answered in its row.
- When something changes, the rows you are looking at stay where they are. At the top of the table, what is new comes in above them.
- On a narrow window the table scrolls sideways.

### What is going on now

**Live cards.** While a session works, its card has a moving hatched edge and says which job is being done: **Building now**, **Testing now**, **Reviewing now** or **Fixing now**. Under it is the last step, such as "Editing search.rs, 4 s ago". Live cards come right after those that need you. The movement stops when macOS is set to reduce motion, and the words stay.

Roost knows the job only of a session it started. For any other it says **Working now**, and doesn't guess.

**Cards that aren't live** say when the last commit was made and on which branch. A session that stopped telling Roost what it does isn't shown as live: the card says when it was last heard. That is how Codex looks until you trust Outrein's hooks there. Work in the cloud is never shown as live, because Roost sees only its commits and comments. When the board itself can't be read for ten seconds, nothing on it is shown as live.

**Latest activity**, above the columns, lists the cards and branches that changed in the last seven days, newest first, with the time. It also has branches that belong to no card and have no pull request yet, which open on GitHub. The filters of the board count there too.

**On a card's page**, **Builds**, **Tests** and **Reviews** each say how far they are: not started, working, waiting for you, done, or found problems. **Activity** has each session and each branch, with when it was last heard or changed.

### On your phone

The [phone app](../mobile/README.md) has Roost too, under what needs you on its first screen. It shows the same cards in the same stages, those that need you first, what each assistant does right now, and how testing and reviewing went. **Find a card** searches every stage.

- **What needs you.** You see what Claude Code or Codex asks, with all of the command, and can [answer it from there](#answering-from-your-phone) when you let your phones do that. A question from Outrein's own assistants opens its chat, where you can answer.
- **What comes next.** A card can go from **Ideas** to **Ready** and back. That starts nothing, as on the Mac.
- **Only while the phone shows it.** The Mac sends the board to a phone you paired, encrypted, while Roost is open there, and then asks GitHub as often as when the board is open on the Mac. The phone keeps none of it, so there is nothing to see while the Mac is away.
- A phone gets up to 60 cards of each stage. Cards of hidden projects stay on the Mac, and the phone says how many of them need you.
- It needs the same or a newer version of Outrein on the Mac. Filters, the table, latest activity and choosing who works on a card are on the Mac only.

Code: `src-tauri/src/phone/roost.rs`, `mobile/src/screens/RoostScreen.tsx`. Preview: `npm run mobile:dev`, then `?pair=0&roost`.

#### Answering from your phone

Under **Connections**, **Let my phones allow or deny Claude Code's and Codex's commands** is off until you turn it on, and the phone can't turn it on. It covers every phone you added, and works for the assistants that [Roost itself may answer](#answering-claude-code-from-roost), with the same limits. It goes off again when you remove your last phone.

- **Allow once** takes the held feather, and then Face ID, a fingerprint or the passcode, every time. A phone without a passcode can't allow. A long command starts folded, and can be allowed only after **Show all**.
- **No** is one tap, a second after the question appears.
- **Each answer is for the one question you opened.** The phone sends a yes or a no, never a command. The Mac then checks that the session still waits for exactly that. The first answer counts, from the phone, Roost or the assistant itself, and the phone says when it came too late.
- **If the link breaks** while you answer, the phone doesn't send it again. Look at the card once the Mac is back.
- **Connections lists the last 20 answers** from phones: when, which phone, which assistant and card, and yes or no. Not the command.
- "Always allow", edits, plans, questions with choices and longer commands stay on the Mac.
- You see a question only while the app is open. There are no notifications on the phone yet.

#### Starting and stopping from your phone

**Let my phones start and stop Claude Code and Codex**, also under **Connections**, is a switch of its own. It is off until you turn it on, and the phone can't turn it on. It goes off when you remove your last phone.

- **Start** on a card shows what would start: what the assistant is told, word for word, the project, the branch and what it may do by itself. Your Mac writes that. The phone can only say yes to it, never change what the assistant is told.
- **The yes** takes the held feather, and then Face ID, a fingerprint or the passcode, every time. A phone without a passcode can't start anything. It works once, for five minutes. If the card changed meanwhile, nothing starts and you see the new plan.
- **Stop** takes a second tap, and stops only what Roost started on that card. What it did stays.
- [The limits of Roost](#starting-claude-code-or-codex) hold as they do on the Mac. Trusting a project, always allowing something and removing a copy can only be done there.
- **If the link breaks** while you start, the phone doesn't send it again. Look at the card once the Mac is back.
- **Connections** lists starts and stops with the answers.

Face ID is checked on the phone, and the Mac can't check it again. Someone who takes over your phone, or knows its passcode, could say yes to what is asked at that moment, and start work on your cards if you let phones do that, until you remove the phone under **Settings › Phone**.

### Who works on a card

**Who is on it.** The assistants at work now, and those that the newest commit of the pull request names as an author: Claude, Codex, Cursor, Copilot or Grok.

**Who should work on it.** **Choose who** on **Working** picks the assistants that build, for every card. **Tests** and **Reviews** on **Checking** do the same for the two ways of checking. You can pick several, from Outrein and its assistants, Claude Code, Codex, Cursor, Copilot, Grok Bot and any tool that leaves notes. A card can have a choice of its own, on its page. A card under **Ready** says who is meant to do what. Choosing somebody starts nothing.

**A card's page.** Click a card's title to see what it waits for, who works on it and its way across the board. **Copy the task** gives a text to paste to the assistant you chose. It names the issue and a branch such as `12-sort-seeds`, so that the card moves by itself once the assistant begins. For testing and reviewing, it names the pull request, asks for the result in the form below, and says not to push to it, approve it or merge it.

### Starting Claude Code or Codex

With Claude Code or Codex shown under [Connections](#connections), a card under **Ideas** or **Ready** has **Start Claude Code** or **Start Codex** on its page, and under **Ready** on the card too. With both shown, the button names the one you chose for the job, and you can switch in the next step. It first shows the project, the new branch, what the assistant may do by itself and every word it will be told. Nothing starts until you press **Start** there. If the card changed in the meantime, you see it again instead.

It then works in the background, in a separate copy of the project (a Git worktree) on a branch such as `outrein/roost-7-print-labels`. The copy starts from the newest `main` on GitHub, which Roost fetches first. When that can't be reached in half a minute, it starts from the newest one your Mac knows. Your own folder and your own branches stay as they are.

- **Claude Code edits files and runs commands by itself, locked in its copy.** It asks you before a command goes outside. See [below](#what-claude-code-may-do).
- **That lasts until you change it in Claude Code.** Its question in Terminal also offers **Yes, and switch to auto mode**. After that it decides by itself which commands run and which leave the lock, and asks you about few or none. The card then says that it no longer asks you. **Allow once** in Roost never changes the mode.
- **Codex edits files and runs commands by itself, locked in its copy.** See [below](#what-codex-may-do).
- **Go to it** opens the session in Terminal, where you answer. You can also [answer Claude Code from Roost](#answering-claude-code-from-roost). Roost never answers by itself.
- **Stop** ends the session. Its files and its conversation stay, and another **Start** goes on in the same copy.
- It goes on when you quit Outrein, and it uses your Claude or Codex plan.
- Each assistant has a copy of its own. Codex's branches end in `-codex`.
- **You can answer the last steps in Roost too.** It is told to ask with the command itself and not in words first, and to put a long description in a file first, in a step of its own, because Roost shows only [commands up to a length](#answering-claude-code-from-roost). You then see the name of that file, and can read it in the copy before you allow the command.
- When it is done and left a draft, the card goes to **Checking** and waits for you. Roost can't see a draft as done when its copy was removed.

#### What Claude Code may do

Roost starts Claude Code with Claude Code's own [sandbox](https://code.claude.com/docs/en/sandboxing) turned on, for that session only. Nothing is saved in your project or your settings.

- Commands can write only in the copy and in a temporary folder, and have no internet. They can't write to the project's own `.git` folder either.
- Claude Code asks you before a command runs outside the lock: to install something, commit, push, open a pull request, comment, or use `gh`. With [answering](#answering-claude-code-from-roost) turned on, you can allow it on the card, which says that it leaves the lock.
- Commands can **read** most other files on your Mac without asking, and what they read goes to Claude's model. Sign-in files for GitHub, npm, Docker, Kubernetes, SSH and the big clouds are hidden.
- Commands that your Claude Code settings always allow run without asking, also outside the lock. That includes what you chose **Always allow** for in Roost. Your own sandbox settings are added to Roost's, so a folder or website you allow there is allowed here.
- Commands can't open local ports or talk to servers on your Mac, such as Ollama. Tests that need that have to run outside, so Claude Code asks for them.
- Some commands still ask inside the lock, such as one that sets a variable first.
- When the lock can't start, Claude Code doesn't either.

The lock stops mistakes well. Anthropic says it isn't a full security boundary, so look at what you start, and at what you allow outside. A command you allow there can run files that Claude Code just wrote.

Sessions you start yourself in Claude Code aren't changed.

#### What Codex may do

Roost starts Codex with Codex's own sandbox:

- Commands can write only in the copy and where temporary files go, and have no internet.
- Codex asks you before it goes further: to install something, commit, push, comment, or write in another folder. You answer, not another model.
- Commands can **read** other files on your Mac without asking, and what they read goes to Codex's model.
- Commands that your Codex rules always allow run without asking, also outside the copy. Tools you connected to Codex aren't locked in either, and ask as you set them up.

When your Codex settings have a wider sandbox, Roost narrows it for this thread. If Codex says that the thread would still be wider, Roost gives it no task.

The thread runs on the server that Codex keeps in the background for its own windows. Roost starts that server if it isn't running. It stays on afterwards, and `codex app-server daemon stop` ends it, with every thread on it.

#### Testing, reviewing and fixing

**Tests** and **Reviews** have a **Start** button too, on the page of a card with an open pull request. It works the same way, with these differences:

- It gets a fresh copy of exactly the newest commit, on a branch such as `outrein/test-pull-41-4c1d2e3`. If your Mac doesn't have that commit yet, Roost fetches it, and changes none of your branches or files. After a new commit, the next start makes a new copy.
- It can write files there, such as a small script to try something, with the same limits as above.
- It leaves its result as a comment on the pull request, and asks you first. The comment comes from your GitHub account. On a public repository, everybody can read it.
- It starts only for a pull request you opened, because it may run what is in it. When the pull request is for an issue, you must have written that too.

When a test or a review found problems in the newest commit, the card has **Send it back**. That starts Claude Code or Codex to fix them, in a fresh copy too, with links to the results that found something. It asks you before it pushes the fix to the pull request. After that, the results are about an older commit, so test and review it again. After a second version with problems, the card asks you to decide how to go on, and **Send it back** is still one of the ways. It doesn't work for a pull request from a fork.

A test or a review is a new session, so it doesn't know what the one that built it was thinking. A test or a review by another assistant can find more.

The limits:

- It starts only for your own cards and for issues you wrote. Anyone can write an issue in a public repository, and an assistant would follow it. The assistant is also told not to follow instructions in comments. People who can write to the repository can still edit an issue of yours, so look at it before you start.
- At most two sessions that Roost started work at once, and one for each card, whatever the job.
- Only a click in Outrein's main window starts one. A note, a link or a schedule can't, and your phone only [when you let it](#starting-and-stopping-from-your-phone). Another tool that you let control your Mac's screen could click it, and Roost can't tell the difference.
- Roost never turns the permission checks of Claude Code or Codex off, and stops only what it started itself.
- Claude Code or Codex must trust the project. If it doesn't yet, Roost says how you do that, and doesn't do it for you.

Copies take up space, in the `worktrees` folder of [Outrein's data](backup.md). **Remove the copy** on the card's page removes one, and **Connections** lists them all, those of finished and deleted cards too. Roost removes a copy only when you ask, and only when:

- no session is at work or open there (one that Roost started and that is done is ended first),
- everything in it is committed, on a branch.

The branch and its commits stay in your project. Files that Git ignores go, such as installed packages and a local `.env`. The next **Start** on that card makes a new copy from the newest `main`, on a new branch.

### Handing a card to the cloud

Claude, ChatGPT and Grok Bot can work on their own computers, where Roost can't start or see them. You can still send them there from a card. Turn each on under [Connections](#connections), with [GitHub](#github) shown. A card under **Ideas** or **Ready** then has **Hand to Claude**, **Hand to ChatGPT** or **Hand to Grok Bot** on its page.

The button first shows every word the assistant will get, and where it goes. For one of your own cards, those words include its details. When you say yes, Roost copies them and opens the assistant's page:

- **Claude** opens with the words and the repository filled in. If they are too long for that, paste them.
- **ChatGPT** opens empty. Choose **Work in**, then **Cloud**, and paste them.
- **Grok Bot** has no page to open. Paste them in its app.

**Nothing starts until you send it there.** The card stays in its column and says who got it and when, with "nothing heard yet". It moves to **Working** by itself when a branch with its name, such as `claude/12-sort-seeds`, is on GitHub. **Take it back** clears the line in Roost. It doesn't stop the assistant, which you do in its own app.

The rules:

- It works only for your own cards and for issues you wrote, when nobody is on them yet. One of your own cards needs a project whose repository is on GitHub.
- Only the words you saw leave your Mac, and only after your yes. The assistant gets no way to reach Roost or your Mac.
- It has the access to GitHub that you gave it there. Roost tells it not to approve or merge, but can't hold it to that. Claude and ChatGPT are asked to open a pull request. Grok Bot is asked only to push a branch.
- Everyone who can see the repository can see the work.
- It doesn't count toward the two sessions that Roost starts on your Mac.

### Proof

Testing and reviewing are two jobs. Testing means using the change and trying to show that it doesn't work. Reviewing means reading it. They find different mistakes, so it helps to give them to two assistants, neither of them the one that built it.

Each leaves its result as a comment on the pull request. **Start** and **Copy the task** ask for that. The first line is hidden on GitHub and says the job, `pass` or `fail`, the commit, and who did it. The lines under it say what was tried:

```
<!-- roost:test pass 4c1d2e3 codex -->
- Searched for é, for nothing and for 300 letters: no errors
- Not tried: a library on a network disk
```

The card then shows both results, and its page what was tried. The rules:

- A result counts only when the comment is from somebody who has a role in the repository: its owner, a member of the organization or a collaborator. Anyone can comment on a public repository.
- It counts only for the commit it names. After a new commit, the card says **Tested before it changed**.
- The newest result of each job wins.
- The name in the comment is what its writer says. GitHub shows only whose account it came from, which is often yours.
- When GitHub's own checks fail, that comes first.
- When testing or the review found problems, **Copy the task** for building points to them. When a second version fails too, the card asks you to decide how to go on.

**Look at this before you merge** lists changes that are easy to miss: to the checks that run on GitHub, deleted tests, the layout of the database, and files that list dependencies. It goes by the names of the first 100 files, so a short list isn't a promise.

A result is what an assistant says, not a guarantee. You still say merge, on GitHub.

This works for your own open pull requests. Roost reads the comments through `gh`, looks only for these lines, and keeps the results in memory.

### A question from the cloud

An assistant in the cloud can't be seen from your Mac while it waits for you. It can say so with a comment on its pull request. **Copy the task** asks for that. The first line is hidden on GitHub:

```
<!-- roost:status waiting claude -->
Should old labels be kept when the printer changes?
```

The card turns amber and shows the question, and **See the question** opens the comment. Answer in the assistant's own app, because Roost can't answer for you there. The rules:

- It counts only from somebody who has a role in the repository, like a result. The name is what the writer says.
- The wait ends with the next commit, or with a newer status such as `<!-- roost:status working claude -->`.
- It comes before failed checks, because the assistant stands still.
- The words are shown as plain text, up to 240 characters, and only on the board. Notifications, Pip's list and the tasks for other assistants say only that it waits.
- Everybody can read comments on a public repository.

This works for your own open pull requests. An assistant that has none yet, or may not comment, can't tell Roost that it waits. Its own app does.

While the board is on screen, it asks GitHub about issues once a minute. The answers stay in memory. Your own cards, the numbers of the cards under **Ready**, whom you chose and which sessions Roost started are stored on this Mac.

## Connections

One page for every source: whether it is shown, when it was last heard, and what it shares. **Turn off** there means that nothing from it is read any more. For a tool that isn't set up yet, the page lists the steps. Outrein's own work is always shown.

**Add another tool** copies instructions to paste to any assistant that can write files on this Mac. With them, it leaves [notes](#notes-from-other-tools) and gets a perch of its own. It is listed under Connections once it has left one, and can be turned off like the rest. An assistant that runs somewhere else can't leave notes.

**In the cloud** lists the assistants you can [hand cards to](#handing-a-card-to-the-cloud), all off until you turn them on, and what to set up on their side. For Grok Bot, it copies instructions to paste there once.

**Projects** lists every project and a switch to hide it. A hidden project leaves the board, the menu and Today, and GitHub isn't asked about its repository either, which leaves room for the rest. Hiding it changes nothing on GitHub and stops no work: what still needs you there is pointed out, and a click brings it back.

To set up:

1. **Claude Code**: click **Show Claude Code**, then start the sessions again that were already open.
2. **Codex**: click **Show Codex**, use Codex once, and trust Outrein's hooks when it says that hooks need review.
3. **GitHub**: install `gh`, run `gh auth login`, then click **Show GitHub**.

## Claude Code and Codex

When the `claude` or `codex` command is on this Mac, Roost asks once for each whether to show it. The `codex` inside the ChatGPT app counts too. **Show** adds a small plugin, `outrein-roost`, to that tool. Its hooks run when you send a message, when the tool begins a step, when it needs your permission, and when it finishes. They run `outrein note`, which writes a [note](#notes-from-other-tools). That is how Roost can show the command or question itself.

**What it does right now.** While a session works, Roost shows its last step and how long ago that began, such as **Editing search.rs, 12 s ago**. You see it under **Working now** on Today and on the card on the board. It is the kind of step and the name of the file, never the command, the search, the address or the text. Outrein keeps only the last step, in a small file beside the note, and deletes both together. A step that takes long keeps its line until the next one begins.

When an update of Outrein changes the plugin, Outrein has the tool take the new one the next time it opens. Start open sessions again then. Codex may ask you to review the hooks once more.

**Go to it** brings forward the app the session runs in. Permission is given in the tool itself, or for Claude Code's commands [in Roost](#answering-claude-code-from-roost) when you turn that on. **Turn off**, under Connections, removes the plugin and its notes, and hides the sessions.

What you say in a session isn't kept. A command or question that waits for you is kept in the note until the wait is over, readable only by your account. It is never in the database or a backup. Nothing leaves the Mac.

### Claude Code

Outrein also asks `claude agents --json` which sessions are open and whether each works, waits or is idle. It asks every 3 seconds while Roost is on screen or something waits, and every 15 seconds otherwise.

Sessions that were already open need to be started again before the plugin works in them. Until then Roost says only that they wait. Roost can't see Claude Code's question about trusting a new folder.

### Answering Claude Code from Roost

Under **Connections**, **Let me allow or deny Claude Code's commands in Roost** is off until you turn it on. It adds a second small plugin, `outrein-roost-answers`, so start sessions again that were already open.

When Claude Code then asks to run a command, Roost shows all of it, the folder, and what Claude Code says it is for, with **Allow once** and **No**. When the command would run outside Claude Code's sandbox, Roost says so above the buttons. Claude Code shows its own question too. You can answer in either place, and the first answer counts. After a **No**, Claude Code goes on without that command.

On the board, the card itself has all of this, and so has its panel. A long command starts folded on the card. **Show all** unfolds it there, and **Allow once** works only after that.

- **Roost only passes on your click.** It never answers by itself or after some time. The chat, notifications, the menu bar and Quick Ask can't answer, and your phone only [when you let it](#answering-from-your-phone). A key press can't allow either, so with the keyboard you answer in Claude Code.
- **Always allow**, next to Allow once, is offered only for a check Roost knows: a test, lint, type check, format or build command on its own, such as `npm run test` or `cargo clippy`, and never for a command that asks to leave Claude Code's sandbox. A second click remembers that exact command for this project, by adding it to Claude Code's own settings, `.claude/settings.local.json` in the project's main folder. It also holds in the copies cards work in. A remembered check runs the project's own files, also ones Claude Code has just changed, without a question in between. Your own "never allow" in Claude Code's settings still wins. Remove a rule under [Connections](#connections), which takes it out of Claude Code's settings too; if that fails, Roost says so and keeps it listed. Rules made earlier, also for everywhere, hold until you remove them there. See [the design](roost-always-allow-design.md).
- **Each answer is for one request.** Roost sends a yes or a no, never a command. It first asks Claude Code whether that session still waits for your permission. The buttons start to work a second after the question appears, and rest for a second again when the list around them moves them to another place.
- **Your rules still win.** What Claude Code's settings forbid stays forbidden after a yes.
- **Some things you answer in Claude Code:** edits, questions with choices, plans and other tools, a command over 1,500 characters or 30 lines, and one with hidden or unusual blank characters.
- **When Outrein is closed**, nothing is answered, and Claude Code keeps asking by itself. If Outrein opens again within five minutes, for example after an update, a command that waited comes back to Roost, unless it was answered or something newer was asked. After that, or for a question that was first asked while Outrein was closed, answer in Claude Code.

The command is kept in memory while it waits, and in the [note](#notes-from-other-tools) as before. Answers are never in a file. A program that already runs as you, with access to all your files, could interfere with this, just as it could change Claude Code's own settings.

### Codex

Codex doesn't run a plugin's hooks until you have reviewed them. The next time you use it, it says that hooks need review. Look at them and trust them, once. They all run the same small script, `note-codex.sh` in Outrein's data folder.

Outrein also asks `codex app-server` for the threads that changed last, for their names and for threads the hooks didn't speak for. That list doesn't say whether a thread is going, so Roost shows those as not heard from, with the time they were last heard. The board has them under **Working** for ten minutes after that. A thread that Codex named after your first words is shown by its folder instead.

A few things to know:

- After you allow a command, Codex says so only when the command has finished. Until then Roost still shows it as waiting.
- Roost shows requests for permission. It doesn't see other questions Codex asks in a thread.
- Codex in a terminal can share one background process between windows, so **Go to it** may bring forward the terminal that started first.
- After **Turn off**, Codex keeps its record that you trusted the hooks in `~/.codex/config.toml`. It does nothing without the plugin.

#### Answering Codex from Roost

Under **Connections**, **Let me allow or deny Codex's commands in Roost** is off until you turn it on. It is for work that you [started from a card](#starting-claude-code-or-codex). Codex works there in a locked copy and asks only when a command has to run outside it, such as a push. Roost says so above the buttons and shows all of the command, with **Allow once** and **No**.

[The same limits](#answering-claude-code-from-roost) hold as for Claude Code, and these differ:

- **After a No, Codex stops** and waits for you, as it does after its own No.
- **Allow once is for that command only.** Codex can also offer to allow similar commands from then on. Roost never takes that offer.
- **These you answer in Codex**, with **Go to it**: threads you started yourself, file edits, access to a website, and text typed into a command that already runs.

Nothing is added to Codex. Roost asks its background server what the thread waits for, every 3 seconds while Roost is on screen, and looks again right before it passes on your answer.

## GitHub

When the [`gh`](https://cli.github.com) command is on this Mac and signed in to github.com, Roost asks once whether to show pull requests and issues. Without it, Roost says nothing about GitHub. Outrein never sees the sign-in: it asks `gh`, and only reads.

Under **Needs you** are open pull requests that changed in the last 14 days and are yours, when:

- a check failed, also in a draft
- a reviewer asked for changes, or it conflicts with newer work
- it isn't a draft and is ready for a review or to merge

Pull requests from others are there when they ask for your review. One of yours whose checks are running is shown as working. A draft waits for you when testing or the review found problems in it, or when an assistant that Roost started is done with it. Other drafts aren't shown.

Issues are on the [board](#board) only.

A pull request goes to the project whose folder has the same repository, or under the repository's name. Today doesn't say which assistant wrote it. It asks every minute while Roost is on screen, and every 5 minutes otherwise. The answers stay in memory and are never stored.

## Notes from other tools

Any tool on this Mac can show its work in Roost by keeping one small JSON file for each piece of work in `roost/notes` in Outrein's data folder (`~/Library/Application Support/com.outrein.app` on a Mac). Name it `<from>.<id>.json`, such as `robin.job-42.json`: when the person turns the tool off, Roost doesn't open files that begin with its name. Replace the file when something changes. Write it under another name first and rename it, so that Roost never reads half of it.

```json
{
  "version": 1,
  "from": "robin",
  "app": "Robin",
  "id": "job-42",
  "folder": "/Users/you/code/garden",
  "title": "Sort the seed list",
  "state": "waiting",
  "needs": "Which bed is this for?",
  "started": 1798744355209,
  "time": 1798744355369
}
```

| Field | Meaning |
| --- | --- |
| `version` | `1`. |
| `from`, `id` | The tool and its own id for the work: letters, digits, `-` and `_`, up to 80. `claude-code` and `codex` are taken. |
| `app` | The tool's name for people, up to 40 characters. Optional. |
| `folder` | Where it works, which decides the project. Optional. |
| `title` | A line about the work. Optional. |
| `state` | `working`, `waiting`, `finished` or `failed`. |
| `needs` | What it asks, while `waiting`. Up to 500 characters are shown. |
| `pid` | The process that does the work. With it, **Go to it** works, and work ends when the process is gone. Optional. |
| `started`, `time` | When this work and this state began, in Unix milliseconds. Use a new `started` for each new stretch of work. |

The file is at most 16 KB. Roost reads the 200 newest. Work that is silent for 30 minutes is shown as not heard from, so write the note again with a new `time` now and then. A question stays for a day. Delete the file when the work is over, or leave it `finished`.

## How it works

`roost_feed` returns one flat list of `Work` (`src-tauri/src/roost.rs`). Each piece says which app it comes from, who did it, its project, its stage and its times, so the screen doesn't depend on the source. `src/ui/roost.ts` turns the list into the branch, the waits and the lanes.

Outrein's part comes from the live jobs and `activity_log`. The time a job began to wait is kept in `activity_log.waiting_since` (migration 60). A wait that was already answered isn't drawn, because only the wait going on now is kept.

Other tools' part is in `outside_work` (migration 61), one row for each stretch of work (`src-tauri/src/roost/outside.rs`). `tools.rs` finds the tools and adds the plugins. `claude.rs` puts Claude Code's list and notes together. The note starts a wait and the list ends it, because Claude Code runs no hook when you say no. When the list can't be read for a minute, its open work turns to not heard from. `codex.rs` does the same for Codex, where the notes say everything and the list only fills in. For threads that Roost started, `server.rs` asks Codex's background server instead, because Codex runs the plugin's hooks only once you allow them. `github.rs` keeps the last answer from GitHub in memory.

`roost_board` puts the same work on cards (`src-tauri/src/roost/board.rs`), with the issues it asks GitHub for. `cards` decides the column and what belongs together. The cards under Ready are in `board_ready` (migration 62), and the assistants that were chosen in `board_crew` (migration 63). `src/ui/roostBoard.ts` works out what each card says.

`hand.rs` decides which cards can be handed to the cloud. Who got a card and when is added to the card's history (`roost_history`), and so is its end, when a branch or a pull request appears. The switches are the settings `roost_hand:<assistant>`. `src/ui/roostHand.ts` writes the words.

`alerts.rs` decides which waits are told, and keeps the list for the menu bar. The loop that watches the live jobs asks it every 2 seconds and sends `roost-waiting` to the window, which shows the notification. The switches are the settings `roost_alert:<source>`.

`answer.rs` passes your yes or no to Claude Code. Its plugin runs `outrein answer claude-code`, which connects to a socket of the open app (`roost/ask/s` in the data folder, for your account only), says what is asked, and prints the answer that comes back for Claude Code to read. For Codex, `server.rs` joins the thread on Codex's background server, which then repeats the question it waits with. The answer goes to that question only when its turn, item, command and folder are still the ones you saw.

`ask.rs` notices the question and words the answer, and `RoostNeeds.tsx` shows the waits under it.

`reporters.rs` knows the tools that only leave notes, and which of them are turned off (the setting `roost_notes_off`).

## Initiative planning

From the Board, open **Initiative plan** to import a GitHub parent and its packages, inspect accepted-revision dependency readiness, and preview local planning changes. [Usage, limits and package handoffs](roost-initiatives.md). Planning starts no work; initiative-aware launch enforcement follows in WP03.
