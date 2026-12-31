# Roost

**Roost** is the home for work: what needs you first, then each project's day. It has its own row in the sidebar, above **Library**, with a dot when something needs you or has finished since you last looked.

It shows Outrein's own work, Claude Code's sessions when you turn them on, and any tool that leaves [notes](#notes-from-other-tools). Codex comes next.

Preview: `?preview=1#roost`, `?preview=1#roost-claude`, `?preview=1#roost-quiet`.

## The screen

- **The headline** counts what needs you, and the line under it says where to start. No model writes it.
- **The branch.** Outrein always has a perch. Each of your assistants with work today has one too. Click a perch to see only that one, and click it again to see everything.
- **Needs you.** The longest wait is on top. **Allow** and **Deny** are there when the question can be answered in place. A recipe offers **Approve** or **Resume**. **Open** goes to the chat or page. A few things have no start time, such as the Dream Journal, and sit last.
- **Projects today.** A lane for each assistant in each project, from the first work today until now. Green is finished, amber is working, and the striped part is time spent waiting for you. Failed and stopped work have marks of their own. Click a stretch to open it. Another tool's work goes to the project whose folder or repository it is in. If there is none, it goes under its own folder's name. The rest is under **Other work**. Dashed work hasn't been heard from: the tool stopped answering, so Roost doesn't claim to know how it ended.
- **All activity** opens the full list, with search, **Stop**, **Retry** and older days. See [Activity](activity.md).

Clearing finished work under All activity takes it off Roost too.

## Claude Code

When the `claude` command is on this Mac, Roost asks once whether to show it. **Show Claude Code** does two things:

- Outrein asks `claude agents --json` which sessions are open and whether each works, waits or is idle. It asks every 3 seconds while Roost is on screen or something waits, and every 15 seconds otherwise.
- It installs a small plugin, `outrein-roost`, in Claude Code. Its hooks run when you send a message, when Claude Code needs permission or an answer, and when it finishes. They run `outrein note claude-code`, which writes a note. That is how Roost can show the command or question itself.

Sessions that were already open need to be started again before the plugin works in them. Until then Roost says only that they wait.

**Go to it** brings forward the app the session runs in. Permission is given in Claude Code, never from Roost. **Turn off**, at the end of the screen, removes the plugin and its notes, and hides the sessions.

What you say in a session isn't kept. A command or question that waits for you is kept in the note until the wait is over, readable only by your account. It is never in the database or a backup. Nothing leaves the Mac.

Roost can't see Claude Code's question about trusting a new folder.

## Notes from other tools

Any tool on this Mac can show its work in Roost by keeping one small JSON file for each piece of work in `roost/notes` in Outrein's data folder (`~/Library/Application Support/com.outrein.app` on a Mac). Replace the file when something changes. Write it under another name first and rename it, so that Roost never reads half of it.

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
| `from`, `id` | The tool and its own id for the work: letters, digits, `-` and `_`, up to 80. `claude-code` is taken. |
| `app` | The tool's name for people, up to 40 characters. Optional. |
| `folder` | Where it works, which decides the project. Optional. |
| `title` | A line about the work. Optional. |
| `state` | `working`, `waiting`, `finished` or `failed`. |
| `needs` | What it asks, while `waiting`. Up to 500 characters are shown. |
| `started`, `time` | When this work and this state began, in Unix milliseconds. Use a new `started` for each new stretch of work. |

The file ends in `.json` and is at most 16 KB. Roost reads the 200 newest. Work that is silent for 30 minutes is shown as not heard from, so write the note again with a new `time` now and then. A question stays for a day. Delete the file when the work is over, or leave it `finished`.

## How it works

`roost_feed` returns one flat list of `Work` (`src-tauri/src/roost.rs`). Each piece says which app it comes from, who did it, its project, its stage and its times, so the screen doesn't depend on the source. `src/ui/roost.ts` turns the list into the branch, the waits and the lanes.

Outrein's part comes from the live jobs and `activity_log`. The time a job began to wait is kept in `activity_log.waiting_since` (migration 60). A wait that was already answered isn't drawn, because only the wait going on now is kept.

Other tools' part is in `outside_work` (migration 61), one row for each stretch of work (`src-tauri/src/roost/outside.rs`). `claude.rs` puts Claude Code's list and notes together. The note starts a wait and the list ends it, because Claude Code runs no hook when you say no. When the list can't be read for a minute, its open work turns to not heard from.
