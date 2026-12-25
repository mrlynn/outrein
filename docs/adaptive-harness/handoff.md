# Handoff to a bigger model

Phase 4 of the [adaptive harness](prd.md). When a small model falls short, the chat can offer to carry on with a bigger model you already have. Nothing switches without a yes.

## When it is offered

A suggestion needs one of two reasons:

- **The turn got stuck** and the [guard](guard.md) stopped it.
- **The turn needed something this model measured as weak at**: fewer than 70% of its probes passed, over two or more. Outrein judges what a turn needed by what it did, not by guessing from the topic:

| It needed | When the turn |
| --- | --- |
| Tool calls | called any tool. The probes used are for the way of calling tools this model uses here |
| Code | edited a code file, or answered with a code block |
| JSON | was asked for JSON |

The second kind appears once for each model in a chat, and never in a recipe. A weakness Outrein hasn't measured is never a reason.

## Which model it names

The model must be installed on one of your servers, able to chat, at least 1.2 times bigger, and known to fit in this Mac's memory. Bigger means more parameters, or a bigger file when a server doesn't say. Among those, one that measured well at what the turn needed comes first, then the next size up.

A model that itself measured as weak at the same thing is never named. For a weakness, the bigger model must have measured clearly better, or not have been measured. In that case the card says it may not do better. With nothing that qualifies, there is no card, unless you connected a cloud provider.

## The cloud, if you connected one

With a provider connected in Settings › Models, the card can also offer to send this one job to a cloud model, with a guess at the cost and what gets sent. It stands beside a bigger model on this Mac, or alone when there is none. The chat keeps its own model. Goals, headless runs and other work without a person never see this offer. See [where models run](../where-models-run.md#bigger-models-from-your-own-cloud-account).

## Saying yes or no

**Continue with …** switches the chat to that model and sends a short message: pick up where it stopped after a stuck turn, or look over the last answer otherwise. **Not now** puts the card away. Sending something else also counts as no.

After a stuck turn, the suggestion is part of the stopped note, not a second card.

To stop suggestions for one model, set **Bigger models** to "Never suggest one" in its "Tuned for this model" list.

## Goals and headless runs

Nobody is there to ask, so they follow one setting, off by default: Settings → Agent & Tools → **Let stuck goals and headless runs use a bigger model**. When it is on:

- a goal whose turn got stuck runs its remaining turns on the bigger model, and says so
- `outrein run` carries on once with the bigger model. `--handoff on|off` decides for one run. The result's `model` is then the bigger one, and `handoff` has `from`, `to`, `reason` and the stuck turn's `traceId`. With `--jsonl`, both turns' events are sent, so there are two `finished` events

Only a stuck turn leads to a handoff here. Lab and Compare always measure the model they were given.

## In Runs

The turn that led to the offer has a "Suggested …" step with the reason, in the Repair lane. If you said yes, the next turn has a "Continued with …" step.

## Known limits

- The limits (70%, and 1.2 times bigger) are first guesses, not tested on real models yet.
- A bigger model isn't always better. The card says when it hasn't been measured.
- Loading a bigger model can take a while the first time.
- The offer isn't shown again after you quit the app.

Previews: `?preview=1#handoff` and `?preview=1#handoff-stuck`.
