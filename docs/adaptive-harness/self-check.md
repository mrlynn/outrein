# Self-check before the final answer

Phase 3 of the [adaptive harness](prd.md). A model that tends to miss parts of a request looks over its answer once before the turn ends. It keeps the answer or fixes clear mistakes.

## When it runs

It is one of the settings in the "Tuned for this model" list, called Self-check. On its own it is on only when the model passed fewer than 80% of its instruction or JSON probes, over two or more. You can turn it on or off for any model.

Even when it is on, it stays out of the way when:

- the profile has a verify command, or the caller gave the task its own check, because that is better evidence
- the turn stopped early or hit its step limit
- the answer is over 6,000 characters, because the model would have to write it all again
- the request is a few words and no tools were used

It runs once in a turn at most, so it can't loop.

## What happens

The same model gets the request, this turn's tool results and its draft, with no tools and at temperature 0. It replies `OK`, or `FIX:` and the whole corrected answer.

A reply changes the answer only when it is plainly a correction. Anything else keeps the draft: a comment, a reply that was cut off, an error, or a "correction" less than half the length of the draft.

When it fixes something, the answer in the chat is replaced and a small note says so. When it finds nothing, the chat says nothing.

## In Runs

Every check is a step in the Verify lane, with how long it took. A fix keeps the first draft there next to the corrected answer. Its tokens count in the chat's usage.

Headless runs return the corrected answer, and `--jsonl` has a `revised` event with the message.

## Known limits

- A weak model can also be wrong about its own answer. The rule that switches this on is a first guess: it hasn't been compared with and without the check in Lab on a real model yet.
- The draft is visible while the check runs.
