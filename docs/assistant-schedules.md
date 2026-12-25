# Assistants on a schedule

An assistant can work by itself. Open it from the assistant's name in any chat, then **Schedule**. There are two kinds of job, each with days and as many times a day as you like.

![Maily's schedule and what its last runs did](assistant-schedules/schedule-light.webp)

## A task

Your own words, sent as a message at the set time: "Look at my calendar for today and tell me what to prepare." The answer is a chat of its own. The chat of the run before is archived when the next one starts, unless you pinned it or wrote in it.

The assistant has the tools you gave it, with these limits, because nobody is there to ask:

- A tool set to Ask is refused.
- Connected apps can be read, not changed, and only by a model on this Mac.
- Once it has read a connected app, the web, commands, plugins, MCP servers, image tools and subagents are off for the rest of the run. An email or an invitation could otherwise ask it to pass on what it read. The list of what stays on is `AFTER_READING` in `agent.rs`.
- Edits that wait for your review are rejected.

## Clear my inbox

This is the one job that changes something without asking. It moves clutter in Gmail out of the inbox and under a label, "Cleared by Maily".

1. **The list is read by code**, newest first. Starred and important email, threads you wrote in, and what this job already looked at are left out.
2. **The model is asked about one email at a time**, with the sender, the subject, the first words and Gmail's tab. It has no tools. It answers clear or keep, and why. An answer that can't be read keeps the email.
3. **Anyone you have ever written to is kept**, whatever the model said.
4. **Code adds the label, then takes the email out of the inbox.** It uses Gmail's regular API for this (`connect/gmail.rs`), in one step per email, and only changes labels there. It can't send, delete or open a link.

So the worst an email can talk the model into is where that one email goes.

**Undo** puts back a whole run, and **Put back** one email. Senders you put back aren't cleared by that assistant again. **Try without moving anything** shows what it would clear.

A scheduled run looks at 200 emails at most and one you start at 500, and the next one goes on from there. A try looks at 60. For a big backlog it is quicker to ask in a chat, such as "archive all promotions older than a week": that is one search and one yes. When you change what counts as clutter, email that stayed is looked at again.

Why not the trash: archiving can always be undone, and the trash empties itself after 30 days.

## When it runs

- While your Mac is awake and Outrein is open. Closing the window is fine, because Outrein stays in the menu bar.
- A time that was missed is made up for within 24 hours.
- It waits while a chat is going, and while Sleep or Ratchet is at work. One job runs at a time.
- When Gmail needs a new sign-in the job pauses and says so once. It is made up for after the sign-in.
- Running Now shows it, with Stop. A notification says what it cleared, that a task is answered, or that something went wrong.

The model is the assistant's own, or the one you were using when you saved the schedule. Clearing the inbox needs one on this Mac.

## Apps, plugins and single tools

**About › Which apps and plugins may it use?** lists each connected app, plugin and MCP server. Switch one on for everything it offers, or open it and tick single tools. Inside a chat every change in a connected app still asks.

## Where it lives

`src-tauri/src/jobs/` has the schedule, the runs and the inbox. The tables are `assistant_jobs`, `assistant_runs` and `assistant_run_mail` (v53). The last one keeps the sender, subject and reason of each email a run looked at, on this Mac and in your backups. Deleting the schedule deletes them. The window is `src/components/AssistantSchedule.tsx`.

To see how a model sorts twenty made-up emails:

```sh
cd src-tauri
OUTREIN_JOBS_URL=http://127.0.0.1:8080/v1 cargo test --lib jobs::tests::real -- --ignored --nocapture
```
