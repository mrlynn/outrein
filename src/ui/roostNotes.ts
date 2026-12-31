/** One note, as docs/roost.md explains it. */
export const NOTE_EXAMPLE = `{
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
}`;

/** What to paste to an assistant, so that it shows its own work in Roost. */
export function noteInstructions(folder: string): string {
  return `Show your work in Roost, the Outrein screen on this Mac that lists what my assistants do.

For each piece of work, keep one small JSON file in this folder. Make the folder if it is missing:
${folder}

Name the file <from>.<id>.json. For example, robin.job-42.json:

${NOTE_EXAMPLE}

- "version" is always 1.
- "from" is your own short id, and "id" is your id for the work. Use letters, digits, - and _ only. "claude-code" and "codex" are taken.
- "app" is your name for people. "folder" is where you work. "title" is a line about the work.
- "state" is working, waiting, finished or failed. Use waiting only when you need me, and say what you ask in "needs".
- "started" and "time" are when this work and this state began, in Unix milliseconds.
- Write the file again when the state changes, and every 20 minutes while you work, with a new "time".
- Write it under a name that doesn't end in .json first, then rename it.
- Never put passwords, keys or what I said to you in it.`;
}
