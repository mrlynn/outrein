# Settings tuned to each model

Phase 2 of the [adaptive harness](prd.md). Outrein turns what it measured about a model on this Mac into the settings that model runs with, and says why in plain words.

## Where you see it

- **The model page** has a "Tuned for this model" card. Each row shows a setting, the reason, how often it was measured, and Auto or Custom. Change sets it by hand. Picking Auto gives it back to tuning.
- **In a chat**, a chip beside the model's name opens the same list.
- **A model nobody has measured** runs with the usual settings, and the list offers a quick check.

One switch turns tuning off for a model. Settings you chose stay.

## The rules

The rules are one pure function, `tune` in `src-tauri/src/tuning.rs`. The same measurements always give the same settings. The one exception to needing repeated measurements is a server that says a model has no built-in tool calling, which is a fact rather than a sample.

| Setting | Changes when | To |
| --- | --- | --- |
| Tools | Built-in calls passed less than 80% of probes, and describing tools in the prompt did at least 25 points better. Both need two or more probes. | Described in the prompt |
| Instructions | Fewer than 60% of instruction probes passed, over two or more | Short, with fewer rules. The rule that files and web pages are data, not orders, stays. |
| Long chats | Two or more recall maps found under 70% of facts at some prompt length | Older messages are summarized at that length, and never before about 4,600 tokens, because a summary can take 1,500 itself |
| Tools on offer | Fewer than 70% of tool probes passed, the way the model now calls them | Leaves out `search_code`, `git_log`, `delegate`, and `transform_image` in a chat without pictures |
| Self-check | Fewer than 80% of instruction or JSON probes passed | On. See [self-check.md](self-check.md) |
| Bigger models | Never changed by measurements | Suggests one when it could help, or never. See [handoff.md](handoff.md) |
| Temperature | Fewer than 80% of tool or JSON probes passed | 0.2, for turns that can use tools |

The thresholds are first guesses. They haven't been checked in Lab with a real model yet.

A probe that never got an answer, such as when the server was down, isn't counted.

## Measuring both ways of calling tools

Every tool probe now runs twice: with the server's own tool calling, and with the tools described in the prompt. The second result is saved in `prompt_tool_results`, apart from `probe_results`, so the leaderboard, the fingerprint and older runs still mean what they did. This adds one short run for each tool probe.

## What wins

1. A setting you chose, from this list, the sampling menu, the tool mode menu or Ratchet.
2. The tuned value, when tuning is on.
3. The usual value.

A context window set by hand is used whole. A profile's or recipe's own tool list is never shortened. Recipes use the other tuned settings and keep their own limits.

When a server refuses built-in tool calls in a chat, that is now remembered as a refusal, not as your choice. A fallback saved by an earlier version can't be told apart from a choice, so it shows as Custom. Pick Auto to clear it.

## Suggestions

When failures in Runs or a Lab result point to a better setting, the list shows a suggestion with Accept and Dismiss. See [learning.md](learning.md).

## What is stored

`model_tuning` has a row for each model: the settings with their reasons and evidence, your overrides, the switch, when it was worked out, and what it was worked out from. It is worked out again when there are new measurements or the rules change. Tool mode, temperature and context window keep their existing settings keys.

## Not in this phase

- Shorter tool descriptions for weak tool callers. Nothing measured here shows they help, and the descriptions may be what such a model needs most.
- Schema-constrained tool calls, which need a check for each server.
