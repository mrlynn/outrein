# Self-improvement (Ratchet): the backlog

The backlog is the list of things the loop could work on next. It sits under the charter on the project page. [Cycles](ratchet-cycle.md) work through approved items: tune items as settings changes, fix and tool items as code changes on a branch, bench items as draft bench tasks for you to finish.

## Where ideas come from

**Collect Ideas** (or `outrein ratchet backlog PROJECT --collect`) looks at evidence the app already keeps:

| Source | Becomes an item when | Lane |
| --- | --- | --- |
| Tool-call repairs (trace steps) | one model needed the same kind of repair 3+ times in the last 14 days | `fix` for invalid JSON; `tune` for unknown tools, bad arguments, truncation, repetition, ignored instructions |
| Bench misses (the fitness cache) | a visible task didn't pass every run in the model's latest fitness run | `fix` if it never passed, `tune` if it sometimes did |
| Goals | a goal in this project's chats ended stuck, failed or out of budget in the last 14 days | `fix`, plus a `bench` item to turn the failure into a bench task |
| You | you add it | your choice; it goes on top |

Held-out bench tasks are never used: the loop must not learn what they are.

Collecting again updates an item's evidence instead of adding a twin. Each item is keyed by what it's about, such as `bench:<model>:<task>`.

## Checked against the charter

An item is **blocked**, with the reason shown, when:

- its lane isn't one the charter allows, or
- a file it lists is off limits (the charter's own list plus the paths that are always off limits, such as `bench/**` and the loop's own code).

Edit the charter or the item, and it unblocks on the next collection or edit.

## Ordering and decisions

- Your ideas go on top. Collected items are ranked by source (bench misses, then repairs, then goals), by how much evidence there is, and by whether they target the charter's primary metric and model. Once you move an item, collecting keeps its place.
- **Approve** marks an item as one the loop may try. `fix` and `tool` items need a **check** first: a command that fails now and should pass after. `tune` items are judged by fitness instead.
- **Park** sets an item aside for now. **Drop** sets it aside and remembers why. A dropped idea only comes back if its evidence at least doubles, so the loop doesn't go in circles.
- **Delete** is only for your own ideas. Collected ones are dropped instead, so they stay remembered.

## Where it lives

The `ratchet_items` table (migration v36), one row per item, deleted with the project. The code is `src-tauri/src/ratchet_backlog.rs`, which the always-off-limits `ratchet*.rs` rule covers, so the loop can't change how its own work is chosen.

## Headless

```sh
outrein ratchet backlog "My Project"              # the list, with counts by state
outrein ratchet backlog "My Project" --collect    # collect first, then the list and a report
outrein ratchet add "My Project" "Trim the system prompt for 9B models" --lane tune --why "..."
outrein ratchet add "My Project" "Fix fenced tool calls" --lane fix --check "cargo test --lib fenced" --file src-tauri/src/prompt_tools.rs
outrein ratchet item ITEM_ID approve|park|drop|reopen|top|up|down|delete [--note "why"]
```
