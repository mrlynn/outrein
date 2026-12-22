# The loop and stall guard

Phase 1 of the [adaptive harness](prd.md). Small local models sometimes get stuck: they make the same call again, go round in a circle, or write until they hit the length limit. The guard notices, tells the model first, and stops the turn calmly if it carries on. It runs in every chat, goal, plan and headless run. The code is `src-tauri/src/guard.rs`.

## What it catches

Counts are model steps in one turn, not calls, except for the first row. A batch of calls in one reply was sent before the model saw any result, so it counts once.

| Kind | What it saw | Warns | Stops |
| --- | --- | --- | --- |
| `repeat` | The same call with the same result | 2 calls | 4 calls |
| `similar` | Nearly the same call (case, punctuation and spacing aside) with the same result | 3 | 5 |
| `circle` | Steps in a row that only brought back results the turn already had | 4 | 6 |
| `failing` | One tool failing, with no success of that tool and no file change in between | 4 | 8 |
| `malformed` | Steps in a row whose calls could not be run: broken JSON, an unknown tool, wrong arguments. Also a second call the model server rejects | 3 | 5 |
| `runaway` | A reply that hit the output limit, then a retry that hit it too | the retry's instructions | 2nd reply |

The numbers are first guesses. They should be set again after a baseline from the bench and the Lab on real models.

## What it leaves alone

- A result that changed, such as polling a build. The same call with new output is never a repeat.
- One tool on something new, such as reading forty files, or reading on through one.
- Edits. A successful file change is progress and clears the failure and circle counts, so fix, test, fix, test can run as long as it needs.

A poll whose output never changes still stops at the fourth identical result, as it did before.

## What happens at a stop

1. The model gets one last step with no tools, and is asked for **Done**, **Left to do** and **Next**. If even that runs over the length limit, the stop note stands alone.
2. The chat shows why it stopped and four ways on:
   - **Try again with a hint** starts a message in the composer for you to finish. Nothing is sent until you send it.
   - **Use a stronger model** lists installed models that are bigger and fit in memory, and carries on in the same chat with the one you pick. With none, the button is left out. Size stands in for strength until phase 4 uses measurements.
   - **Break it into smaller steps** asks for a short list and only the first step.
   - **Keep the best answer** puts the note away.
3. Runs records it as a step in the Repair lane, with what was counted.

The note stays with its chat while the app is open, until you go on or put it away.

Goals start their next turn by themselves, so they show the sentence without the buttons. In plan mode a stuck round is asked for its plan early. Recipes keep their own tighter caps and wording. Subagents already stop after eight steps.

Headless runs report `looping: true` and `stuck` with the kind, next to `stepLimit`.

Preview: `?preview=1#agent-stuck`.
