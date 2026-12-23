# Suggestions learned from use

Phase 5 of the [adaptive harness](prd.md). When the same failure keeps coming back in Runs, or Lab shows that one setting beat another, the model's "Tuned for this model" list suggests a change, with the evidence. Nothing changes until you accept it.

## Where you see them

At the top of the "Tuned for this model" list, on the model's page and behind the chip in a chat. The chip says when one is waiting, such as "Tuned, 1 suggestion".

- **Accept** makes the change, as if you had picked it from the list. The setting then shows as Custom, and Change can undo it.
- **Dismiss** puts it away. It comes back only when there is at least twice as much evidence. The same goes for one you accepted and later undid.

A suggestion that the evidence no longer supports goes away by itself, for example when you have already changed that setting.

## What leads to one

**Failures in Runs**, over the last 14 days and at most the 200 newest runs for the model. Lab, probe and forked runs are left out, because they try settings on purpose. A kind of failure counts as a pattern after 3 failures in at least 2 runs, or 6 when a retry put every one of them right. Only runs made without the suggested change count.

| What keeps happening | Suggests |
| --- | --- |
| It calls tools that don't exist | The essentials, under Tools on offer |
| Its tool calls can't be read, or their details don't fit | Temperature 0.2, if replies aren't already that steady |
| Details still don't fit at a low temperature | The essentials, under Tools on offer |
| It repeats itself at a low temperature | Temperature 0.7 |
| It ignores an instruction | Short instructions, then Self-check |
| Calls fail much less with the other way of calling tools | That way. It needs 10 calls each way, and a gap of at least 20 points |

Replies that are cut off have no setting in this list, so they are left to Ratchet.

**Lab experiments** that changed only the tool mode or only the temperature. The newest experiment for each setting counts, with at least 6 tests on each side, when one side clearly passed more. "Clearly" is the rule Lab's own scorecard uses: the two ranges of mean plus or minus spread don't overlap. The side that lost must be what the model uses now, or the model must be on its own default temperature.

There is one suggestion for each setting at most. A Lab result is a direct comparison, so it overrules a guess from failures. Built-in tool calling is never suggested for a model whose server refused it.

The thresholds are first guesses. They haven't been checked with a real model yet.

## One list, shared with Ratchet

Suggestions are items in [Ratchet's backlog](../backlog.md), in the same `ratchet_items` table. They belong to a model rather than a project, so they appear in every project's backlog, with Accept and Dismiss. Collect Ideas looks for them too.

The two don't raise the same thing twice:

- While a suggestion answers a kind of failure, or did in the last 14 days, Ratchet's own idea for that failure is left out. If you dismiss the suggestion, Ratchet's idea can come back.
- When you have approved Ratchet's idea, or it was finished in the last 14 days, there is no suggestion from those failures.

Ratchet still tries things a setting can't fix, such as its own notes for a model, and measures them before you decide. It never accepts a suggestion.

## Where it lives

The rules are in `src-tauri/src/ratchet_learning.rs`, which is off limits to Ratchet, like the rest of how it chooses its work. Migration v43 lets a backlog item have no project.
