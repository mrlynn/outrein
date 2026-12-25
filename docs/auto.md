# Auto

On Auto, Pip picks the model for a message from the ones you have. New chats
start on Auto once you have two or more models that can chat, fit in memory and
run on this Mac, on any server. With one model there is nothing to pick.

A model you pick yourself always wins, and new chats keep to it until you
choose Auto again at the top of the model menu. Chats you already had stay on
their model, as do projects and assistants with a model of their own.

## Your chats stay on this Mac

Auto only picks models that run on this Mac.

- **A server on another computer**, at home or on the internet, is left alone
  until you turn on **Let Outrein use it by itself** in Settings › Models. The
  same switch lets goals and sleep use a cloud server. Changing the address
  turns it off again. See [Where models run](where-models-run.md).
- **Ollama's cloud models** are never picked, even though Ollama lists them
  beside your own.

You can still pick any of these yourself. If you then turn Auto on in that chat,
it moves to a model on this Mac.

## What it knows

Nothing about particular models is written into the rules. Before each choice
Outrein asks every server what is installed and loaded, so a new download joins
and a deleted model drops out by itself. For each model it looks up:

| What | Where it comes from | Until that is known |
| --- | --- | --- |
| How good it is | Job kits run on this Mac, then the scores that ship with Outrein for the same weights | A cautious guess from its size |
| Tool calls | How its tool calls went here, once there are enough | Half the chance if its server says it wasn't made to call tools, else no effect |
| Speed and load time | Job kits and your last steps with it | A guess from its size, and from how much models write on average for that kind of job. It leans against a model nobody has timed |
| Fits in memory | Its size against the memory budget. One that has run well here fits, and so does one Outrein's own runs show working on a Mac with no more memory, unless you set the budget | |
| Pictures, longest message | The server | Treated as unable to see pictures |

**Test it here** in the Model hub replaces the guess about quality with a
measurement. See [kits.md](kits.md).

Models that turn text into speech, pictures or numbers are left out.

## How it chooses

Models that can't take the message are out: no eyes for a picture, a window too
short for the message and its files, too big for this Mac, or no room beside a
model that has to stay in memory. The memory rules give way when nothing else is
left, since they rest on estimates.

A loaded model has to stay while a chat or another job is using it, or when its
server can't be told to unload it. An idle one in the built-in engine or in
Ollama on this Mac leaves memory when Auto picks a model that needs the room, and
the note under the message says so.

For the rest, it adds up the seconds until a good answer:

```
wait to load and read + time to do the work + chance of a poor answer × what that costs
```

What a poor answer costs is the dial in the menu: 20 seconds for **Quick**, 60
for **Balanced**, 180 for **Careful**.

- **In a chat**, the model stays while it is loaded and can take the message.
- **In a new chat**, a loaded model stays unless another one saves at least 10
  seconds and a fifth of the time.
- **The kind of work** nudges the choice. It comes from the assistant's own job
  kit, then the files, then a few plain words in the message. Twelve jobs in a
  kit leave a lot to luck, so a kit's score moves a model's overall score only
  part of the way.

No other model is asked.

The choice shows under the message when it is news: the first in a chat, a
change, or a wait for a model to load. **Why this one?** lists what was
compared, and Runs keeps the same numbers. **Use this** answers again with
another model and takes the chat off Auto.

## Where it doesn't apply

- Lab, Compare, bake-offs, job kits, goals and Quick Ask use the model you name.
- An assistant with a model of its own uses it. Auto comes back when you leave.
- A bigger model offered when a turn gets stuck still waits for your yes. See
  [handoff.md](adaptive-harness/handoff.md).

## Watching

While you pick the models, Outrein notes what Auto would have picked, and
changes nothing. The notes hold model names and times, not your messages, and go
when the chat is deleted.

```sh
outrein route --notes                    # how often you and Auto agreed
outrein route "Fix the failing test"     # what it would pick now, and why
outrein route "What is this?" --image --care careful
outrein route "Next" --chat CHAT_ID      # as the next message of a chat
```

## Known limits

- The costs, the margins and the guesses from size are first settings. They have
  been checked against always using the best model on one Mac: an M4 Pro with
  48 GB. Auto chose that model for all 60 job kit jobs and did as well, 56 passed
  against 55 with one try each. That isn't an independent check, since the scores
  Auto starts from come from the same kits.
- Where one model is best at every kind of work, as there, Auto gives you that
  model and nothing more. It helps when you don't know which one that is, when it
  can't see a picture or take a long message, or when it isn't worth the wait.
- Memory other apps use isn't counted, and neither is the memory a long chat
  takes.
- Outrein can't see whether another app is using a model in Ollama. Ollama
  finishes an answer under way before it unloads one, then loads the model again
  when that app next asks.
- It doesn't learn yet from which answers you kept or asked for again.
- A server on this Mac that passes messages on to a cloud, such as a proxy, looks
  like any other server on this Mac.
- The plain words it looks for are English.

The rules are in `src-tauri/src/auto.rs`, and what is known about each model in
`src-tauri/src/roster.rs`.
