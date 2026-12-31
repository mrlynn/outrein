# Roost

**Roost** is the home for work: what needs you first, then each project's day. It has its own row in the sidebar, above **Library**, with a dot when something needs you or has finished since you last looked.

For now it shows Outrein's own work. Work from other tools on the same Mac comes next, starting with Claude Code and Codex.

Preview: `?preview=1#roost`, `?preview=1#roost-quiet`.

## The screen

- **The headline** counts what needs you, and the line under it says where to start. No model writes it.
- **The branch.** Outrein always has a perch. Each of your assistants with work today has one too. Click a perch to see only that one, and click it again to see everything.
- **Needs you.** The longest wait is on top. **Allow** and **Deny** are there when the question can be answered in place. A recipe offers **Approve** or **Resume**. **Open** goes to the chat or page. A few things have no start time, such as the Dream Journal, and sit last.
- **Projects today.** A lane for each assistant in each project, from the first work today until now. Green is finished, amber is working, and the striped part is time spent waiting for you. Failed and stopped work have marks of their own. Click a stretch to open it. Work outside a project is under **Other work**.
- **All activity** opens the full list, with search, **Stop**, **Retry** and older days. See [Activity](activity.md).

Clearing finished work under All activity takes it off Roost too.

## How it works

`roost_feed` returns one flat list of `Work` (`src-tauri/src/roost.rs`). Each piece says which app it comes from, who did it, its project, its stage and its times, so the screen doesn't depend on the source. `src/ui/roost.ts` turns the list into the branch, the waits and the lanes.

Outrein's part comes from the live jobs and `activity_log`. The time a job began to wait is kept in `activity_log.waiting_since` (migration 60). A wait that was already answered isn't drawn, because only the wait going on now is kept.
